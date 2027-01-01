//! Triggered abilities, the stack, priority and counterspells (engine.py: queue_triggers ... counter_side_effects).
//!
//! Triggers wait in `g.trig_queue` until whatever is resolving finishes, then go on the stack in APNAP order. A
//! card's hook is probed first (run in probe mode until its `trigger_window`, which stops it with `Stop::Probe`) to
//! find out whether it really triggers (CR 603.4: that was settled when the event happened), then pushed, then run for
//! real top first: its `trigger_window` gives every player priority on it and says whether it was countered. When nobody
//! could respond, the batch resolves without the stack, after a probe pass (`triggered_now`) that probes only the hooks
//! marked `CardImpl::checks_on_trigger` (those with an intervening "if", CR 603.4).

use crate::ai;
use crate::engine::altcost;
use crate::engine::cast::discard_worst;
use crate::engine::cast::{self, castable, casts_this_turn, on_cast, spell_imp};
use crate::engine::choice::{AiPick, Spec, TrigChoice};
use crate::engine::cost::{Cost, Paid};
use crate::engine::gycast;
use crate::engine::hooks::run_hook;
use crate::engine::life::{check_state, gain, lose_life};
use crate::engine::mana::{can_pay, pay};
use crate::engine::values::{colors_of, commander_out, has_type, may_target_player, pval, target_players};
use crate::engine::zones::{Enter, Tokens, add_treasure, die, draw, enter, make_tokens};
use crate::flow::{Probe, Res, Stop};
use crate::hooks::{TrigAct, Trigger};
use crate::human::Target;
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::gy_casters;
use crate::state::{AimRule, Ctx, DataKey, Game, StackItem, StackKind, Val};
use crate::sym::Sym;
use crate::tag::Tag;
use std::cell::Cell;

// ------------------------------------------------------------------ the trigger queue
/// triggered abilities that just triggered: on the stack now, or once the spell resolving has finished
pub fn queue_triggers(g: &mut Game, entries: Vec<Trigger>) -> Res {
    if entries.is_empty() {
        return Ok(());
    }
    queue_triggers_no_flush(g, entries);
    if g.resolving == 0 { flush_triggers(g) } else { Ok(()) }
}

/// put `spent` in the record a permanent enters with (`Game::entering_spent`); returns what was there
fn swap_entering(g: &mut Game, spent: (u32, bool)) -> (u32, bool) {
    let was = (g.entering_spent, g.entering_colored);
    (g.entering_spent, g.entering_colored) = spent;
    was
}

/// `queue_triggers` without the flush: for a mover that moves several things first (a mill of ten) and flushes at its
/// end (`flush_if_idle`, or `flush_gy_shuffles` for a graveyard shuffle).
pub fn queue_triggers_no_flush(g: &mut Game, mut entries: Vec<Trigger>) {
    if entries.is_empty() {
        return;
    }
    for t in &mut entries {
        t.cast_etb = g.last_cast_etb;
        t.cast_spent = (g.entering_spent, g.entering_colored);
    }
    // Effects that make a trigger happen an additional time add up (CR 603.2d: a trigger happens 1 + n times, and such an
    // effect does not apply to what another one made). So each trigger that is not itself a repeat (a Panharmonicon-style
    // copy made where the event was fired) gets its cast-event copies plus the source extras that apply to it.
    let mut extra = vec![];
    for t in entries.iter().filter(|t| !t.repeat) {
        let event = match &t.act {
            TrigAct::Hook { event: crate::hooks::Event::Cast, call } => {
                let copies = crate::engine::hooks::total_trigger_copies(g, t.controller, "cast", t.src);
                copies.max(0) as usize + veyran_extra(g, t.controller, call)
            }
            _ => 0,
        };
        let k = event + holder(g, t).map_or(0, |s| extra_for_cause(g, s, cause_of(t)));
        extra.extend(std::iter::repeat_n(Trigger { repeat: true, ..t.clone() }, k));
    }
    entries.extend(extra);
    g.trig_queue.extend(entries);
}

/// Veyran: "If you casting or copying an instant or sorcery spell causes a triggered ability of a permanent you control
/// to trigger, that ability triggers an additional time." Here for card code's cast hooks; magecraft and compiled
/// triggers count it where they are made.
fn veyran_extra(g: &Game, p: PlayerId, call: &crate::hooks::Call) -> usize {
    let crate::hooks::Call::Cast { caster, c } = call else { return 0 };
    let d = g.db.get(*c);
    usize::from(*caster == p && (d.instant || d.sorcery) && crate::engine::values::has(g, p, Tag::Veyran))
}

/// whose ability a queued trigger is: Tandem Lookout gives its ability to each paired creature, so what doubles that
/// creature's triggers (Harmonic Prodigy for a Wizard) doubles this one
fn holder(g: &Game, t: &Trigger) -> Option<PermId> {
    match &t.act {
        TrigAct::Hook { call: crate::hooks::Call::DamageOpp(hit), .. }
            if t.src.is_some_and(|s| g.perm(s).name == "Tandem Lookout") =>
        {
            hit.source.or(t.src)
        }
        _ => t.src,
    }
}

/// Put what `queue_triggers_no_flush` queued on the stack, when nothing is resolving.
pub fn flush_if_idle(g: &mut Game) -> Res {
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        flush_triggers(g)?;
    }
    Ok(())
}

/// `flush_if_idle`, only when a graveyard shuffle (`TrigAct::GyShuffle`) is waiting: the movers that queue one
/// (`zones::gy_arrival`) call this, so a game without those cards never has its other pending triggers (Wildwood
/// Scourge's, a warp exile, a look-ahead copy's) resolved earlier than before.
pub fn flush_gy_shuffles(g: &mut Game) -> Res {
    if g.trig_queue.iter().any(|t| matches!(t.act, TrigAct::GyShuffle { .. })) {
        flush_if_idle(g)?;
    }
    Ok(())
}

/// The permanent whose leaving a trigger is for: what a `Dies`, `Leaves`, `Sacrifice` or compiled "dies" trigger hears.
fn cause_of(t: &Trigger) -> Option<PermId> {
    use crate::hooks::{Call, Sacrificed};
    match &t.act {
        TrigAct::Hook { call: Call::Dies { m, .. } | Call::Leaves { m }, .. } => Some(*m),
        TrigAct::Hook { call: Call::Sacrifice { what: Sacrificed::Perm(m), .. }, .. } => Some(*m),
        TrigAct::Dsl { ctx, .. } => ctx.event_perm,
        _ => None,
    }
}

/// `extra_for`, for a trigger of src caused by `cause` leaving: when a doubler left alone, src (which stays) counts the
/// doubler's extra for what its leaving caused (CR 603.10a), as recorded by `note_leaving`.
pub fn extra_for_cause(g: &Game, src: PermId, cause: Option<PermId>) -> usize {
    if let (Some(c), Some((n, _, Some(leaver)))) = (cause, extra_record(g, src))
        && c == leaver
    {
        return n;
    }
    extra_for(g, src)
}

/// Additional instances of src's triggered ability (CR 603.2d): apply only to originals, never repeats.
pub fn extra_for(g: &Game, src: PermId) -> usize {
    if let Some(n) = lki_extra(g, src) {
        return n;
    }
    extra_live(g, src)
}

fn extra_live(g: &Game, src: PermId) -> usize {
    usize::from(crate::impls::cloud::doubles(g, src))
        + crate::impls::t45_heliod_zur::delney_extra(g, src)
        + crate::impls::t45_urdragon::throne_extra(g, src)
        + crate::impls::t45_heliod_zur::prodigy_extra(g, src)
}

/// An upper bound on the additional instances `extra_live` gives any one source of `p`'s: each live permanent of p's that
/// can supply one (Roaming Throne, Delney, Harmonic Prodigy, a Cloud that doubles; keep it in step with `extra_live`), counted
/// once. For a forecast that has no source to ask yet (a card about to enter).
pub fn source_extra_ceiling(g: &Game, p: PlayerId) -> usize {
    g.player(p)
        .perms
        .iter()
        .filter(|&&m| {
            let x = g.perm(m);
            x.on_bf
                && !x.phased
                && matches!(
                    x.name,
                    "Cloud, Midgar Mercenary" | "Delney, Streetwise Lookout" | "Roaming Throne" | "Harmonic Prodigy"
                )
        })
        .count()
}

/// Everything a leave must remember, before battlefield membership or attachments change.
/// A wipe records all sources at its first leave, including listeners that survive it (CR 603.10a).
pub fn note_leaving(g: &mut Game, m: PermId) {
    note_copier_leaving(g, m);
    if extra_record(g, m).is_some_and(|(_, batch, _)| g.cur_batch != Some(batch)) {
        g.perm_mut(m).data.remove(DataKey::LkiExtra);
    }
    if !g.perms.iter().any(|x| {
        x.on_bf
            && !x.phased
            && !x.neutered
            && matches!(
                x.name,
                "Cloud, Midgar Mercenary" | "Delney, Streetwise Lookout" | "Roaming Throne" | "Harmonic Prodigy"
            )
    }) {
        return; // No live source doubler: do not record source extras.
    }
    let batch = g.cur_batch.unwrap_or(0);
    if g.cur_batch.is_some() && extra_record(g, m).is_some_and(|(_, b, _)| b == batch) {
        return;
    }
    let sources = if g.cur_batch.is_some() {
        g.perms.iter().enumerate().filter(|(_, x)| x.on_bf).map(|(i, _)| PermId(i as u32)).collect()
    } else {
        vec![m]
    };
    for src in sources {
        let n = extra_live(g, src);
        g.perm_mut(src).data.set(DataKey::LkiExtra, Val::List(vec![Val::Int(n as i64), Val::Int(batch as i64)]));
    }
    // a doubler that leaves alone: the sources that stay hear its leaving with its doubling, whatever it was
    if g.cur_batch.is_none() && is_source_doubler(g.perm(m)) {
        let staying: Vec<PermId> = g.perms.iter().filter(|x| x.on_bf && x.id != m).map(|x| x.id).collect();
        for src in staying {
            let n = extra_live(g, src);
            if n > 0 {
                let rec = vec![Val::Int(n as i64), Val::Int(0), Val::Int(m.0 as i64)];
                g.perm_mut(src).data.set(DataKey::LkiExtra, Val::List(rec));
            }
        }
    }
}

fn is_source_doubler(x: &crate::state::Perm) -> bool {
    !x.phased
        && !x.neutered
        && matches!(
            x.name,
            "Cloud, Midgar Mercenary" | "Delney, Streetwise Lookout" | "Roaming Throne" | "Harmonic Prodigy"
        )
}

/// Trigger copiers that leave: Gandalf the White, Teysa Karlov and Drivnod, as they leave, are written down (with the
/// wipe they leave in) so what their leaving causes, and what leaves with them, still triggers an additional time
/// (CR 603.10a). While a Gandalf is on the battlefield, or one left in this wipe, every permanent that leaves keeps
/// whether it was legendary or an artifact (it is read after it is gone, with the Ring-bearer's legend). Nothing is
/// written without one of them.
fn note_copier_leaving(g: &mut Game, m: PermId) {
    let copier = |x: &crate::state::Perm| {
        !x.phased && !x.neutered && matches!(x.name, "Gandalf the White" | "Teysa Karlov" | "Drivnod, Carnage Dominus")
    };
    let batch = g.cur_batch.unwrap_or(0);
    // (a copier is card code, so it is in `g.hooks` while it is on the battlefield)
    let gandalf_live = g.hooks.iter().any(|&h| {
        let x = g.perm(h);
        x.on_bf && !x.phased && !x.neutered && x.name == "Gandalf the White"
    });
    let left_with = g.cur_batch.is_some()
        && g.left_copiers
            .iter()
            .any(|&v| matches!(g.perm(v).data.get(DataKey::LkiCopier), Some(Val::Int(b)) if *b as u32 == batch));
    if !gandalf_live && !left_with && !copier(g.perm(m)) {
        return;
    }
    if gandalf_live || left_with {
        let leg_art = crate::impls::legends::legendary(g, m) || crate::engine::values::is_artifact_perm(g, m);
        g.perm_mut(m).data.set(DataKey::LkiLegArt, Val::Bool(leg_art));
    }
    if copier(g.perm(m)) && g.player(g.perm(m).owner).alive {
        g.perm_mut(m).data.set(DataKey::LkiCopier, Val::Int(batch as i64));
        g.left_copiers.push(m);
    }
}

/// (extras, the wipe, the doubler that left alone) written by `note_leaving`
fn extra_record(g: &Game, src: PermId) -> Option<(usize, u32, Option<PermId>)> {
    match g.perm(src).data.get(DataKey::LkiExtra) {
        Some(Val::List(v)) if v.len() == 2 => Some((v[0].int() as usize, v[1].int() as u32, None)),
        Some(Val::List(v)) if v.len() == 3 => {
            Some((v[0].int() as usize, v[1].int() as u32, Some(PermId(v[2].int() as u32))))
        }
        _ => None,
    }
}

fn lki_extra(g: &Game, src: PermId) -> Option<usize> {
    let (n, b, leaver) = extra_record(g, src)?;
    // a record for a doubler that left alone is for what that leaving caused only (`extra_for_cause`)
    (leaver.is_none() && (!g.perm(src).on_bf || g.cur_batch == Some(b))).then_some(n)
}

/// A loop of mandatory triggers that nothing ends is a draw (CR 104.4b). Far above what a real loop takes: a library
/// drawn out by a damage loop is some hundred batches.
const LOOP_LIMIT: u32 = 10_000;

pub fn flush_triggers(g: &mut Game) -> Res {
    let mut batches = 0;
    while !g.trig_queue.is_empty() && !g.over {
        batches += 1;
        if batches > LOOP_LIMIT {
            crate::glog!(g, "*** the triggers never end: the game is a draw");
            g.trig_queue.clear();
            (g.over, g.winner, g.wintype) = (true, None, Some("draw"));
            break;
        }
        let mut batch = std::mem::take(&mut g.trig_queue);
        if g.dsl_depth > 1 {
            // a nested loop leaves what triggered too deep to the outermost one
            (g.trig_queue, batch) = batch.into_iter().partition(|t| t.deferred);
            if batch.is_empty() {
                break;
            }
        }
        resolve_batch(g, batch)?;
    }
    Ok(())
}

/// the triggers queued since the queue was `mark` long go on the stack now, even while another effect is resolving:
/// they are a cast's own triggers, which wait above the spell that caused them, not for that effect to end (CR 601.2i,
/// 603.3b). What that effect queued before the cast still waits for it
pub fn flush_since(g: &mut Game, mark: usize) -> Res {
    if g.trig_queue.len() <= mark || g.over {
        return Ok(());
    }
    let mine = g.trig_queue.split_off(mark);
    let depth = g.held_triggers.len();
    g.held_triggers.append(&mut g.trig_queue);
    g.trig_queue = mine;
    let prev = std::mem::take(&mut g.resolving);
    let r = flush_triggers(g);
    g.resolving = prev;
    let older = g.held_triggers.split_off(depth.min(g.held_triggers.len()));
    g.trig_queue.splice(0..0, older);
    r
}

/// the seats in APNAP order: `first` (the active player, else the controller of the first trigger) and then each seat
/// in turn order; every seat, in seat order, when there is no `first`
fn apnap_seats(g: &Game, first: Option<PlayerId>) -> Vec<PlayerId> {
    match first {
        Some(a) => std::iter::once(a).chain(g.after(a)).collect(),
        None => g.players.iter().map(|q| q.id).collect(),
    }
}

/// active player's triggers first (they go on the stack first, so resolve last), then in turn order
pub fn apnap(g: &Game, mut ts: Vec<Trigger>) -> Vec<Trigger> {
    let order = apnap_seats(g, g.active.or_else(|| ts.first().map(|t| t.controller)));
    ts.sort_by_key(|t| order.iter().position(|&q| q == t.controller).unwrap_or(99)); // stable
    ts
}

/// `ts`, which `apnap` ordered, in the order the no-response path resolves it (CR 603.3b, 101.4): the active player puts
/// their triggers on the stack first and each other player in turn order after, so they resolve the other way round,
/// the last seat's group first and the active player's last. Each controller's group keeps its order (a stable sort), and
/// a controller no seat names (99, as in `apnap`) goes first, as it is pushed last on the stack path. A batch with one
/// controller is not touched.
pub fn apnap_resolution_order(g: &Game, ts: &mut [Trigger]) {
    let Some(first) = ts.first().map(|t| t.controller) else { return };
    if ts.iter().all(|t| t.controller == first) {
        return;
    }
    let seats = apnap_seats(g, g.active.or(Some(first)));
    // (never `len - pos`: overflow checks are on in release)
    ts.sort_by_key(|t| std::cmp::Reverse(seats.iter().position(|&q| q == t.controller).unwrap_or(99)));
}

/// Does this trigger resolve after the others that go on the stack with it (a hook marked `CardImpl::late` for its
/// event, or a madness trigger)? A madness trigger resolves ahead of its controller's other late triggers (`late_order`).
pub fn is_late(g: &Game, t: &Trigger) -> bool {
    if matches!(t.act, TrigAct::Madness { .. }) {
        return true; // after the controller's other triggers of the discard: Bone Miser's {B}{B} can pay the madness cost
    }
    let (TrigAct::Hook { event, .. }, Some(src)) = (&t.act, t.src) else { return false };
    g.perm(src).cd.and_then(|c| g.registry.get(c)).is_some_and(|imp| imp.is_late(*event))
}

/// Does this trigger resolve before the others that go on the stack with it (a hook marked `CardImpl::first` for its
/// event: Near-Death Experience's and Triskaidekaphile's upkeep wins)?
pub fn is_first(g: &Game, t: &Trigger) -> bool {
    let (TrigAct::Hook { event, .. }, Some(src)) = (&t.act, t.src) else { return false };
    g.perm(src).cd.and_then(|c| g.registry.get(c)).is_some_and(|imp| imp.is_first(*event))
}

/// Is this trigger a hook marked `CardImpl::checks_on_trigger` for its event (its ability has a CR 603.4 intervening
/// "if")? The no-response path probes only these (`triggered_now`).
fn checked_on_trigger(g: &Game, t: &Trigger) -> bool {
    let (TrigAct::Hook { event, .. }, Some(src)) = (&t.act, t.src) else { return false };
    g.perm(src).cd.and_then(|c| g.registry.get(c)).is_some_and(|imp| imp.is_checked_on_trigger(*event))
}

/// Within each controller's group (`apnap` keeps a group together), the late triggers resolve last: after the others in
/// the order the batch resolves in, and among them a madness trigger before the others (its cast pays first: Faith of
/// the Devoted pays from what is left; the controller orders them, CR 603.3b). `late_last`: the batch resolves first
/// to last (nobody could respond); otherwise it goes on the stack in this order and the last one pushed resolves
/// first, so the late ones are pushed first (other late, then madness, then the rest).
/// A trigger marked first (`is_first`) resolves before the rest of its controller's group: first in the `late_last`
/// order, pushed last on the stack.
/// Only triggers marked late or first move, and the madness split changes only a batch that holds a madness trigger.
fn late_order(g: &Game, ts: Vec<Trigger>, late_last: bool) -> Vec<Trigger> {
    let any_first = ts.iter().any(|t| is_first(g, t));
    if !any_first && !ts.iter().any(|t| is_late(g, t)) {
        return ts;
    }
    let mut out = Vec::with_capacity(ts.len());
    let mut i = 0;
    while i < ts.len() {
        let j = (i..ts.len()).find(|&k| ts[k].controller != ts[i].controller).unwrap_or(ts.len());
        let (first, group): (Vec<&Trigger>, Vec<&Trigger>) =
            if any_first { ts[i..j].iter().partition(|t| is_first(g, t)) } else { (vec![], ts[i..j].iter().collect()) };
        let (late, rest): (Vec<&Trigger>, Vec<&Trigger>) = group.into_iter().partition(|t| is_late(g, t));
        let (madness, other): (Vec<&Trigger>, Vec<&Trigger>) =
            late.into_iter().partition(|t| matches!(t.act, TrigAct::Madness { .. }));
        if late_last {
            out.extend(first.into_iter().chain(rest).chain(madness).chain(other).cloned());
        } else {
            out.extend(other.into_iter().chain(madness).chain(rest).chain(first).cloned());
        }
        i = j;
    }
    out
}

/// carry out a trigger's effect
fn call(g: &mut Game, t: &Trigger) -> Res {
    let prev = std::mem::replace(&mut g.last_cast_etb, t.cast_etb);
    let prev_spent = swap_entering(g, t.cast_spent);
    // the trigger's permanent is the source of the damage it deals; what that damage triggers waits for the loop that
    // resolves this trigger (CR 603.3)
    let r = crate::impls::noncombat_damage::resolving(g, t.src, |g| match &t.act {
        TrigAct::Grist { p, src } => {
            let prev = std::mem::replace(&mut g.trig_choice, t.choice.clone());
            let r = crate::impls::t3::grist_reflexive(g, *p, *src);
            g.trig_choice = prev;
            r
        }
        TrigAct::CombatCards { p, a, d, dmg } => crate::cardcode::combat_damage_cards(g, *p, *a, *d, *dmg),
        TrigAct::JaxisDraw { p } => crate::engine::zones::draw(g, *p, 1, false),
        TrigAct::RivazExile { m } => crate::impls::t45_urdragon::rivaz_exile(g, *m),
        TrigAct::WarpExile { caster, m } => crate::impls::generic_paths::warp_exile(g, *caster, *m),
        TrigAct::Hook { event, call } => {
            let src = t.src.expect("a hook trigger has a source");
            let prev = g.trig_ctl.replace((src, t.controller));
            let prev_abs = std::mem::replace(&mut g.trig_abs, t.abs);
            let prev_choice = std::mem::replace(&mut g.trig_choice, t.choice.clone());
            let r = run_hook(g, src, *event, call);
            g.trig_choice = prev_choice;
            g.trig_abs = prev_abs;
            g.trig_ctl = prev;
            r
        }
        TrigAct::EtbOnce { p, m } => {
            let prev_choice = std::mem::replace(&mut g.trig_choice, t.choice.clone());
            let r = crate::engine::zones::etb_once(g, *p, *m);
            g.trig_choice = prev_choice;
            r
        }
        TrigAct::Dsl { p, src, card, idx, ctx } => crate::dsl::run_trigger(g, *p, *src, *card, *idx, ctx),
        TrigAct::Scourge { y, .. } => crate::impls::trostani_counters::scourge_resolve(g, *y),
        TrigAct::Madness { p, c } => crate::impls::madness::resolve(g, *p, *c),
        TrigAct::GyShuffle { owner, c } => crate::impls::eldrazi_core::gy_shuffle(g, *owner, *c),
        TrigAct::CastCounter { p, c, aim } => cast_counter_trigger(g, *p, *c, *aim),
    });
    g.last_cast_etb = prev;
    swap_entering(g, prev_spent);
    r
}

fn next_id(g: &mut Game) -> u32 {
    g.stack_pushes += 1;
    g.stack_pushes
}

fn on_stack(g: &Game, id: u32) -> bool {
    g.stack.iter().any(|it| it.id == id)
}

fn remove_item(g: &mut Game, id: u32) {
    g.stack.retain(|it| it.id != id);
}

fn item(g: &Game, id: u32) -> Option<&StackItem> {
    g.stack.iter().find(|it| it.id == id)
}

fn src_name(g: &Game, src: Option<PermId>) -> String {
    src.map_or_else(|| "A token".into(), |m| g.perm(m).name.to_string())
}

/// the audit's label for a choice made by the hook of `src` for its ability `name` (empty with the audit off)
fn choose_label(g: &Game, src: Option<PermId>, name: &str) -> String {
    if g.probe_audit.is_some() { format!("{} [{name}]", src_name(g, src)) } else { String::new() }
}

/// Run a pending hook trigger in probe mode: up to its `trigger_window`, where it stops with `Stop::Probe` (it triggers:
/// the controller, name and importance it reported), or to its end without reaching one (`None`: its guard failed, or
/// it has no window). A hook must not change the game before its window (CR 603.4: whether it triggers is decided now,
/// it does something only as it resolves); with `Game::probe_audit` on, a probe that does is recorded.
fn probe(g: &mut Game, t: &Trigger) -> Res<Option<Probe>> {
    probe_on(g, t, false)
}

/// The choose pass's run of a hook: `probe_on` with `trig_choosing`, so the hook's `target_window` asks a person and
/// calls the AI's pick, and the probe stops with `Probe::choice` (None: the trigger has no legal choice, or no mode was
/// chosen, so it is not put on the stack: CR 603.3c, 603.3d). Everything else is a probe: it changes nothing.
fn choose_on(g: &mut Game, t: &Trigger, fast: bool) -> Res<Option<Probe>> {
    let prev = std::mem::replace(&mut g.trig_choosing, true);
    let r = probe_on(g, t, fast);
    g.trig_choosing = prev;
    r
}

/// Is this trigger a hook marked `CardImpl::push_choice` for its event (it chooses targets or modes as it goes on the
/// stack)?
fn chooses_on_push(g: &Game, t: &Trigger) -> bool {
    if matches!(t.act, TrigAct::Grist { .. }) {
        return true;
    }
    let (TrigAct::Hook { event, .. }, Some(src)) = (&t.act, t.src) else { return false };
    g.perm(src).cd.and_then(|c| g.registry.get(c)).is_some_and(|imp| imp.chooses_on_push(*event))
}

/// `probe`, saying which path asks: `fast` (the no-response path's `triggered_now` and `audit_drop`) only changes how
/// the audit records it (`ProbeAudit::fast_probes`, `fast_probed`, `fast_impure`), never the probe.
fn probe_on(g: &mut Game, t: &Trigger, fast: bool) -> Res<Option<Probe>> {
    let before = g.probe_audit.is_some().then(|| fingerprint(g));
    // the stack path's probes (a hook may still write a statistic or draw from the RNG before its window) are undone
    // below, after the audit has looked; the no-response path probes only hooks that are pure up to their window
    let saved = (!fast).then(|| (g.players.iter().map(|q| q.stats.clone()).collect::<Vec<_>>(), g.rng.clone()));
    let queued = g.trig_queue.len();
    let prev_ce = std::mem::replace(&mut g.last_cast_etb, t.cast_etb);
    let prev_spent = swap_entering(g, t.cast_spent);
    let prev = std::mem::replace(&mut g.trig_probe, true);
    let prev_wins = std::mem::take(&mut g.probe_wins);
    let prev_chooses = std::mem::replace(&mut g.probe_chooses, false);
    // a probe must not flush a nested batch: whatever it fires is held (and removed again below)
    g.resolving += 1;
    let mut r = call(g, t);
    g.resolving -= 1;
    g.trig_probe = prev;
    g.last_cast_etb = prev_ce;
    swap_entering(g, prev_spent);
    let wins = std::mem::replace(&mut g.probe_wins, prev_wins);
    let chose = std::mem::replace(&mut g.probe_chooses, prev_chooses);
    if chose && g.probe_audit.is_some() && !chooses_on_push(g, t) {
        // the hook asked for a choice (`target_window`) but is not listed in `impls::push_choice`: it would choose late
        let label = audit_label(g, t);
        g.probe_audit.as_mut().expect("probe_audit is on").unregistered_choice.insert(label);
    }
    if r.is_ok() && !wins.is_empty() {
        // a hook with a window for each of its abilities (`trigger_ability_window`) reached the ones that trigger
        let mut first = wins[0].1.clone();
        first.abs = wins.iter().fold(0, |m, (bit, _)| m | bit);
        first.wins = wins.iter().map(|(bit, w)| (*bit, w.name.clone(), w.imp)).collect();
        r = Err(Stop::Probe(first));
    }
    if let Some(before) = before {
        audit_probe(g, t, &before, &r, fast);
    }
    g.trig_queue.truncate(queued);
    if let Some((stats, rng)) = saved {
        for (q, s) in g.players.iter_mut().zip(stats) {
            q.stats = s;
        }
        g.rng = rng;
    }
    match r {
        Err(Stop::Probe(pr)) => Ok(Some(pr)),
        Err(e) => Err(e),
        Ok(()) => Ok(None),
    }
}

/// What the probe audit compares before and after a probe: everything the players hold and the permanents, with each
/// player's report statistics kept apart, the RNG, the step count and the sizes of the stack structures. (The game log
/// is trace only and is not compared.)
struct Fingerprint {
    players: Vec<crate::state::Player>,
    stats: Vec<indexmap::IndexMap<Sym, i64>>,
    perms: Vec<crate::state::Perm>,
    rng: crate::rng::Rng,
    work: u64,
    pushes: u32,
    queue: usize,
    stack: usize,
}

fn fingerprint(g: &Game) -> Fingerprint {
    let mut players = g.players.clone();
    let stats = players.iter_mut().map(|q| std::mem::take(&mut q.stats)).collect();
    Fingerprint {
        players,
        stats,
        perms: g.perms.clone(),
        rng: g.rng.clone(),
        work: g.work,
        pushes: g.stack_pushes,
        queue: g.trig_queue.len(),
        stack: g.stack.len(),
    }
}

/// The report statistics (`Player::stat`) that game code reads back to decide something: a probe that changes one has
/// changed the game, not only a report. Exact names, and the prefixes of the keys built from a name or a permanent.
const GAME_READ_STATS: [&str; 7] =
    ["combo_attempt", "doomsday", "city_blessing", "sf_flips", "mull_try", "mull_n", "mulls"];
const GAME_READ_STAT_PREFIXES: [&str; 2] = ["ty_tn_", "thanos|powerup"];

/// The kind of a trigger for the audit lists: the hook's event, or the engine trigger's name.
fn act_kind(t: &Trigger) -> String {
    match &t.act {
        TrigAct::Hook { event, .. } => format!("{event:?}"),
        TrigAct::Grist { .. } => "Grist".into(),
        TrigAct::CombatCards { .. } => "CombatDamageCards".into(),
        TrigAct::JaxisDraw { .. } => "JaxisDraw".into(),
        TrigAct::RivazExile { .. } => "RivazExile".into(),
        TrigAct::WarpExile { .. } => "WarpExile".into(),
        TrigAct::EtbOnce { .. } => "EtbOnce".into(),
        TrigAct::Dsl { .. } => "Dsl".into(),
        TrigAct::Scourge { .. } => "Scourge".into(),
        TrigAct::Madness { .. } => "Madness".into(),
        TrigAct::GyShuffle { .. } => "GyShuffle".into(),
        TrigAct::CastCounter { .. } => "CastCounter".into(),
    }
}

/// `"<source> [<kind>]"`: how the audit lists name a trigger
fn audit_label(g: &Game, t: &Trigger) -> String {
    let name = match (&t.act, t.src) {
        (TrigAct::Madness { c, .. } | TrigAct::GyShuffle { c, .. } | TrigAct::CastCounter { c, .. }, _) => {
            g.db.get(*c).name.to_string()
        }
        (_, src) => src_name(g, src),
    };
    format!("{name} [{}]", act_kind(t))
}

/// Record one probe in `Game::probe_audit`: `impure` (it changed the game), `stat_only` (only report statistics),
/// `rng_only` (only drew from the RNG: drift, not a defect). `r` says whether it reached a window (`Err(Probe)`).
fn audit_probe(g: &mut Game, t: &Trigger, before: &Fingerprint, r: &Res, fast: bool) {
    let after = fingerprint(g);
    let mut impure: Vec<String> = vec![];
    if before.players != after.players {
        impure.push("players".into());
    }
    if before.perms != after.perms {
        impure.push("permanents".into());
    }
    if before.work != after.work {
        impure.push("work".into());
    }
    if before.pushes != after.pushes || before.stack != after.stack {
        impure.push("stack".into());
    }
    if before.queue != after.queue {
        impure.push("trigger queue".into());
    }
    let mut stats: Vec<String> = vec![];
    for (b, a) in before.stats.iter().zip(&after.stats) {
        for k in b.keys().chain(a.keys()) {
            if b.get(k) != a.get(k) && !stats.iter().any(|x| x.as_str() == *k) {
                stats.push(k.to_string());
            }
        }
    }
    for k in &stats {
        if GAME_READ_STATS.contains(&k.as_str()) || GAME_READ_STAT_PREFIXES.iter().any(|p| k.starts_with(p)) {
            impure.push(format!("statistic {k:?}, which game code reads"));
        }
    }
    let rng = before.rng != after.rng;
    let label = audit_label(g, t);
    let tag = if matches!(r, Err(Stop::Probe(_))) { "" } else { " (no window)" };
    let prompt = matches!(r, Err(Stop::Probe(pr)) if pr.prompt);
    let a = g.probe_audit.as_mut().expect("probe_audit is on");
    a.probes += 1;
    if prompt {
        a.prompt_in_probe.insert(label.clone());
    }
    if !fast {
        a.stack_probes += 1;
    }
    if fast {
        a.fast_probes += 1;
        a.fast_probed.insert(label.clone());
        if !impure.is_empty() {
            a.fast_impure.insert(format!("{label}{tag}: {}", impure.join(", ")));
        }
    }
    if !impure.is_empty() {
        a.impure.insert(format!("{label}{tag}: {}", impure.join(", ")));
    } else if !stats.is_empty() {
        a.stat_only.insert(format!("{label}{tag}: {}", stats.join(", ")));
    }
    if rng && impure.is_empty() {
        a.rng_only.insert(format!("{label}{tag}"));
    }
}

/// The probe audit (`Game::probe_audit`, on only in the census test): counters and findings, over every probe of a game.
/// Entries are `"<source> [<kind>]"`, with a reason after a colon for the first three lists.
#[derive(Debug, Clone, Default)]
pub struct ProbeAudit {
    /// fast-path batches, the ones of two or more triggers, the lone ones, and those whose first trigger to resolve
    /// is a hook that was skipped (it is never probed)
    pub batches: u64,
    pub multi: u64,
    pub lone: u64,
    pub skipped_first: u64,
    /// probes made (both paths)
    pub probes: u64,
    /// the probes the no-response path made (`triggered_now`, `audit_drop`): only hooks marked `checks_on_trigger`
    pub fast_probes: u64,
    /// the hooks those probes were of, `"<source> [<kind>]"`
    pub fast_probed: std::collections::BTreeSet<String>,
    /// the entries of `impure` that came from a no-response-path probe; the rest are the stack path's (report only)
    pub fast_impure: std::collections::BTreeSet<String>,
    /// a probe changed the game: the players, permanents, work, stack, or a statistic game code reads
    pub impure: std::collections::BTreeSet<String>,
    /// a probe changed only report statistics
    pub stat_only: std::collections::BTreeSet<String>,
    /// a probe drew from the RNG and changed nothing else of the game (it may also be in `stat_only`)
    pub rng_only: std::collections::BTreeSet<String>,
    /// a fast-path trigger the probe pass removed that would have triggered at its own slot (T6)
    pub dropped: std::collections::BTreeSet<String>,
    /// the probes the stack path made (every trigger of a batch that goes on the stack)
    pub stack_probes: u64,
    /// a stack-path trigger that was not put on the stack because its probe said it does not trigger, though it triggers
    /// when its slot comes (the stack path's `dropped`): a hook that checks a resolution-time condition before its window
    pub stack_dropped: std::collections::BTreeSet<String>,
    /// a window was given a controller other than the one the trigger had as it triggered (`"<label>: probe P<n>, item
    /// P<m>"` at push, `"<card> [<window>]: window P<n>, item P<m>"` as it resolves): the hook reads its controller from
    /// its source instead of `hooks::trigger_controller`
    pub ctl_mismatch: std::collections::BTreeSet<String>,
    /// a probe stopped at a question to a person: the hook asks before its window (the question comes at push, not as it
    /// resolves)
    pub prompt_in_probe: std::collections::BTreeSet<String>,
    /// choose passes made (a hook's choice was made as it went on the stack, `choose_on`)
    pub choose_passes: u64,
    /// triggers that resolved with every target gone (CR 608.2b: they did nothing), and with some of them gone (they did
    /// the rest); triggers the engine filled a required target for (`ttgt_full`'s forced choice)
    pub fizzled: u64,
    pub partial: u64,
    pub forced: u64,
    /// a hook's chooser picked a target or mode that is not legal (a bug in the hook's `Spec`; the pick was filtered)
    pub chooser_illegal: std::collections::BTreeSet<String>,
    /// a hook chose as it resolved, though it was on the stack (case 4 of `target_window` reached from a batch item)
    pub late_choice: std::collections::BTreeSet<String>,
    /// a hook reached `target_window` but is not listed in `impls::push_choice`
    pub unregistered_choice: std::collections::BTreeSet<String>,
    /// at resolution the AI's chooser would pick another target than the one stored (audit only; the flip PR reports it)
    pub repick_differs: std::collections::BTreeSet<String>,
}

/// The fast path's probe pass (the stack path probes every trigger as it builds the stack): which of `order`, the order
/// the batch resolves in, trigger. `None`: all of them, with nothing probed. CR 603.4: only an intervening "if" is read
/// when the trigger triggers; every other condition is read as it resolves, which the hook's own guard does at its
/// slot. So only a hook marked `checks_on_trigger` is probed. The trigger that resolves first is never probed (nothing
/// happens before it, so its own guard sees the same game), nor is a known one (the engine's and the ability
/// language's: they trigger for sure). Each probed hook is probed now, before any of them resolves, and the
/// controller, name and importance it reports are not used: the trigger keeps its queue-time controller. A hook with a
/// window for each of its abilities (`trigger_ability_window`) keeps the ones that trigger (`Trigger::abs`).
fn triggered_now(g: &mut Game, order: &mut [Trigger]) -> Res<Option<Vec<Option<u8>>>> {
    if let Some(a) = g.probe_audit.as_mut() {
        a.batches += 1;
        if order.len() == 1 {
            a.lone += 1;
        } else if order.len() >= 2 {
            a.multi += 1;
            a.skipped_first += u64::from(!order[0].known);
        }
    }
    let full = g.ttgt_full;
    if order.len() < 2
        || !order[1..].iter().any(|t| !t.known && (checked_on_trigger(g, t) || (full && chooses_on_push(g, t))))
    {
        return Ok(None);
    }
    // None: removed; Some(abilities): it triggers (0: the whole hook, as an unprobed trigger does)
    let mut keep = vec![Some(0); order.len()];
    for i in 1..order.len() {
        let t = order[i].clone();
        if t.known {
            continue;
        }
        if full && chooses_on_push(g, &t) {
            // T-tgt's flip: a hook that chooses targets or modes chooses as the batch begins (CR 601.2c), the first trigger
            // at its own slot, which is the same game (every probe and choose pass is pure); only the AI is on this path
            match choose_on(g, &t, true)? {
                Some(pr) => {
                    order[i].choice = pr.choice;
                    keep[i] = Some(pr.abs);
                }
                None => keep[i] = None,
            }
        } else if checked_on_trigger(g, &t) {
            keep[i] = probe_on(g, &t, true)?.map(|pr| pr.abs);
        }
    }
    Ok(Some(keep))
}

/// Audit only: the probe pass removed `t`. Probe it again where it would have resolved; if it triggers now, its guard
/// failed when the batch began and holds now, which is the change T6 makes: record it. (A hook with no window runs its
/// effect again in this second probe, so the game of an audited run is not the unaudited one; the audit lists such a
/// hook as impure anyway.)
fn audit_drop(g: &mut Game, t: &Trigger) -> Res {
    if g.probe_audit.is_none() || t.known {
        return Ok(());
    }
    if probe_on(g, t, true)?.is_some() {
        let label = audit_label(g, t);
        g.probe_audit.as_mut().expect("probe_audit is on").dropped.insert(label);
    }
    Ok(())
}

/// Audit only, the stack path's `audit_drop`: the probe left `t` off the stack. Probe it again where it would have
/// resolved; if it triggers now, its guard failed when the batch began and holds now: a hook that checks a
/// resolution-time condition before its window (CR 603.4: only an intervening "if" is read as it triggers). Record it.
fn audit_drop_stack(g: &mut Game, t: &Trigger) -> Res {
    if g.probe_audit.is_none() {
        return Ok(());
    }
    if probe_on(g, t, false)?.is_some() {
        let label = audit_label(g, t);
        g.probe_audit.as_mut().expect("probe_audit is on").stack_dropped.insert(label);
    }
    Ok(())
}

/// The choose pass (CR 601.2c, 603.3c, 603.3d): after a person has ordered their triggers, each trigger of the batch that
/// chooses targets or modes is run once more to choose, in the order they go on the stack. A person is asked (the modes,
/// then each target slot; a damage batch asks "the same target for all of them?" once); the AI's pick is called. A trigger
/// with no legal choice, or that chose no mode, is not put on the stack. The choice goes onto the trigger (`Trigger::choice`)
/// and with it onto the stack item, where the hook reads it as it resolves. An `EtbOnce` trigger with a targeted tag
/// chooses through `zones::etb_once_choice`.
fn choose_pass(g: &mut Game, real: Vec<Trigger>) -> Res<Vec<Trigger>> {
    if !real.iter().any(|t| chooses_on_push(g, t) || matches!(t.act, TrigAct::EtbOnce { .. })) {
        return Ok(real);
    }
    g.trig_pending.clear();
    let mut scope: Option<((PlayerId, Option<PermId>), bool)> = None; // the (person, source) whose damage batch is open
    // a person's "the same target for all of them?" question is for several triggers of one source (Terror of the Peaks
    // and its tokens), not for one trigger or for different cards
    let same_source: Vec<usize> = real
        .iter()
        .map(|t| real.iter().filter(|u| u.controller == t.controller && u.src == t.src && u.src.is_some()).count())
        .collect();
    // a person chooses in the order the triggers go on the stack; an AI's triggers of one controller go on the stack in this
    // order and resolve the other way round, so it chooses for the one that resolves first first: a kill goes to it, and
    // the state-based actions after it (CR 704.3) are seen by the ones that follow
    let mut order: Vec<usize> = (0..real.len()).collect();
    let mut i = 0;
    while i < real.len() {
        let j = (i..real.len()).find(|&k| real[k].controller != real[i].controller).unwrap_or(real.len());
        if !crate::human::is_human(g, real[i].controller) {
            order[i..j].reverse();
        }
        i = j;
    }
    let mut slots: Vec<Option<Trigger>> = real.into_iter().map(Some).collect();
    for at in order {
        let mut t = slots[at].take().expect("each trigger is chosen for once");
        let many = same_source[at] > 1;
        let hook = chooses_on_push(g, &t);
        let etb = matches!(t.act, TrigAct::EtbOnce { .. });
        if !hook && !etb {
            slots[at] = Some(t);
            continue;
        }
        let key = (t.controller, t.src);
        if scope.is_some_and(|(k, _)| k != key) || !many {
            if let Some((_, opened)) = scope.take() {
                crate::human::choices::batch_end(g, opened);
            }
        }
        if many && scope.is_none() {
            scope = Some((key, crate::human::choices::batch_begin(g, t.controller)));
        }
        let kept = if hook {
            match choose_on(g, &t, false) {
                Ok(Some(pr)) => {
                    t.name = Some(crate::sym::intern(&pr.name));
                    t.imp = Some(pr.imp);
                    t.choice = pr.choice;
                    true
                }
                Ok(None) => false,
                Err(e) => {
                    g.trig_pending.clear();
                    if let Some((_, opened)) = scope.take() {
                        crate::human::choices::batch_end(g, opened);
                    }
                    return Err(e);
                }
            }
        } else {
            let TrigAct::EtbOnce { p, m } = t.act else { unreachable!() };
            match crate::engine::zones::etb_once_choice(g, p, m) {
                Ok(c) => {
                    if let Some(a) = g.probe_audit.as_mut()
                        && c.choice.is_some()
                    {
                        a.choose_passes += 1;
                    }
                    t.choice = c.choice;
                    c.keep
                }
                Err(e) => {
                    g.trig_pending.clear();
                    if let Some((_, opened)) = scope.take() {
                        crate::human::choices::batch_end(g, opened);
                    }
                    return Err(e);
                }
            }
        };
        if kept {
            if let Some(c) = t.choice.as_deref() {
                g.trig_pending.push(c.clone());
            }
            slots[at] = Some(t);
        } else if g.probe_audit.is_some() {
            crate::glog!(g, "    {}: no legal choice, it is not put on the stack", audit_label(g, &t));
        }
    }
    if let Some((_, opened)) = scope.take() {
        crate::human::choices::batch_end(g, opened);
    }
    g.trig_pending.clear();
    Ok(slots.into_iter().flatten().collect())
}

/// (controller, source, entering permanent) of a hook's enters trigger, one per permanent that entered (a token each:
/// `engine::hooks::queue_etb_per_token`)
type EntersKey = Option<(PlayerId, PermId, PermId)>;

fn enters_key(t: &Trigger) -> EntersKey {
    match (&t.act, t.src) {
        (TrigAct::Hook { call: crate::hooks::Call::Etb { m, .. }, .. }, Some(s)) => Some((t.controller, s, *m)),
        _ => None,
    }
}

/// are `a` and `b` enters triggers of one source and controller for different permanents (the per-token triggers of Terror
/// of the Peaks)? State-based actions are checked between such triggers (CR 704.3), as the old per-token loops did; a
/// trigger's repeats for one permanent (Panharmonicon) and unrelated triggers are left as they were.
fn separate_entrants(a: EntersKey, b: EntersKey) -> bool {
    matches!((a, b), (Some(x), Some(y)) if x.0 == y.0 && x.1 == y.1 && x.2 != y.2)
}

fn resolve_batch(g: &mut Game, batch: Vec<Trigger>) -> Res {
    let mut batch = apnap(g, batch);
    // --- Tiers 1/2 (brago-meren): a Strionic Resonator copies triggers too
    let copier = |g: &Game, q: PlayerId| camera_ready(g, q) || crate::impls::t12_brago_meren::resonator_ready(g, q);
    if !abilities_answered(g, None) && !batch.iter().any(|t| copier(g, t.controller)) {
        // nobody could respond: the last seat's group first and the active player's last (CR 603.3b, as the stack path
        // resolves them), each group in order (a late trigger last in it), without a round of priority
        apnap_resolution_order(g, &mut batch);
        crate::impls::kr_weaponry::karn_first(g, &mut batch, false); // Karn's mana before Thran Weaponry's echo
        let mut order = late_order(g, batch, true);
        // CR 603.4: only an intervening "if" is read when the trigger triggers; every other condition is read as it
        // resolves. So a hook marked `checks_on_trigger` has its guard read now, before the first of them resolves, as
        // on the stack path; one whose guard fails then does not exist
        let keep = triggered_now(g, &mut order)?;
        for (i, t) in order.iter().enumerate() {
            if g.over {
                break;
            }
            match keep.as_ref().map_or(Some(0), |k| k[i]) {
                None => audit_drop(g, t)?,
                Some(0) => call(g, t)?,
                Some(abs) => call(g, &Trigger { abs, ..t.clone() })?,
            }
            if order.get(i + 1).is_some_and(|u| separate_entrants(enters_key(t), enters_key(u))) {
                check_state(g)?; // separate triggers of one source (a token each): state-based actions between them (CR 704.3)
            }
        }
        return Ok(());
    }
    let mut real = vec![];
    // audit only: a trigger whose probe said "no" and where it would have been on the stack (how many real triggers
    // came before it)
    let mut ghosts: Vec<(usize, Trigger)> = vec![];
    for mut t in late_order(g, batch, false) {
        // which hooks really trigger (guards only, no effects yet)
        if t.known {
            real.push(t);
            continue;
        }
        let Some(pr) = probe(g, &t)? else {
            // its guard failed: it doesn't trigger
            if g.probe_audit.is_some() {
                ghosts.push((real.len(), t));
            }
            continue;
        };
        // the item's controller is the one it had as it triggered (CR 603.3a), whoever the hook gave its window
        if pr.controller != t.controller {
            let l = format!("{}: probe P{}, item P{}", audit_label(g, &t), pr.controller.0, t.controller.0);
            if let Some(a) = g.probe_audit.as_mut() {
                a.ctl_mismatch.insert(l);
            }
        }
        if pr.abs == 0 {
            t.name = Some(crate::sym::intern(&pr.name));
            t.imp = Some(pr.imp);
            real.push(t);
        } else {
            // one trigger for each ability that triggers (CR 603.3: two abilities, two triggers), ability 0 resolving
            // first, as on the no-response path
            for (bit, name, imp) in pr.wins.iter().rev() {
                real.push(Trigger { abs: *bit, name: Some(crate::sym::intern(name)), imp: Some(*imp), ..t.clone() });
            }
        }
    }
    let real = crate::human::human::order_triggers(g, real)?; // a person orders their own simultaneous triggers
    let real = choose_pass(g, real)?; // each trigger that chooses targets or modes chooses as it goes on the stack
    // what the resolution loop walks, bottom of the stack first: a trigger on the stack, or (audit) one that was left out
    enum Slot {
        Item(Trigger, u32),
        Ghost(Trigger),
    }
    let mut items: Vec<Slot> = vec![];
    let mut ghosts = ghosts.into_iter().peekable();
    let mut pushed = 0;
    for t in real {
        while let Some((_, gt)) = ghosts.next_if(|(at, _)| *at <= pushed) {
            items.push(Slot::Ghost(gt));
        }
        pushed += 1;
        let id = next_id(g);
        let card = t.src.and_then(|m| g.perm(m).cd);
        let from = match &t.act {
            // no source permanent: the card is the source
            TrigAct::Madness { c, .. } | TrigAct::GyShuffle { c, .. } | TrigAct::CastCounter { c, .. } => {
                g.db.get(*c).name.to_string()
            }
            _ => src_name(g, t.src),
        };
        let mut name = format!("{from}: {}", t.name.unwrap_or("trigger"));
        // --- card-models-2: a compiled trigger's target, player, card or modes are chosen as it goes on the stack
        let mut t = t;
        let (mut target, mut chosen_face, mut dsl_ab) = (None, None, None);
        if let TrigAct::Dsl { p, src, card, idx, ctx } = &mut t.act {
            dsl_ab = Some((*card, *idx));
            if !ctx.locked
                && let Some(c) = crate::dsl::choose_on_push(g, *p, *card, *idx, Some(*src), ctx)?
            {
                (target, chosen_face) = (c.target, c.face);
                **ctx = c;
            }
        }
        // a hook's choice shows on the item: the first permanent and player it targets, and the names, for a responder
        let (target, face) = match t.choice.as_deref() {
            Some(c) => {
                if c.had_targets {
                    name = format!("{name} -> {}", c.describe(g, t.controller));
                }
                (target.or(c.first_perm()), c.first_player())
            }
            None => (target, chosen_face),
        };
        // the spell a cast trigger counters is its target, which a redirect may change as it waits
        let counter = match t.act {
            TrigAct::CastCounter { aim, .. } => Some(aim),
            _ => None,
        };
        let source = t.src;
        let trigger = Some(Box::new(t.clone()));
        g.stack.push(StackItem {
            id,
            controller: t.controller,
            card,
            ctx: Ctx { source, trigger, target, face, counter, dsl_ab, ..Ctx::default() },
            zone: "trigger",
            imp: t.imp.unwrap_or(3.0),
            aff: vec![],
            generic: false,
            kind: StackKind::Trigger,
            name,
            passed: vec![],
            countered: false,
            countered_by: None,
        });
        items.push(Slot::Item(t, id));
    }
    items.extend(ghosts.map(|(_, gt)| Slot::Ghost(gt)));
    // the enters triggers of one source for different permanents that resolve one after the other (a token each: Terror of
    // the Peaks, Forerunner of the Legion): state-based actions are checked between them (CR 704.3)
    let sources: Vec<EntersKey> = items
        .iter()
        .map(|s| match s {
            Slot::Item(t, _) => enters_key(t),
            Slot::Ghost(_) => None,
        })
        .collect();
    for (n, slot) in items.into_iter().enumerate().rev() {
        // the top of the stack resolves first
        if g.over {
            break;
        }
        let (t, id) = match slot {
            Slot::Item(t, id) => (t, id),
            Slot::Ghost(t) => {
                audit_drop_stack(g, &t)?;
                continue;
            }
        };
        if !on_stack(g, id) {
            continue;
        }
        if t.known {
            // the engine's and the ability language's: the window is here
            let first = g.active.unwrap_or(t.controller);
            priority(g, id, first)?;
            let copies = take_copies(g, id);
            let countered = item(g, id).is_some_and(|it| it.countered);
            let aimed = item(g, id).and_then(|it| it.ctx.target);
            let aimed_spell = item(g, id).and_then(|it| it.ctx.counter);
            let mut t = t;
            if let (TrigAct::CastCounter { aim, .. }, Some(now)) = (&mut t.act, aimed_spell) {
                *aim = now;
            }
            if let (Some(c), Some(it)) = (t.choice.as_mut(), item(g, id)) {
                c.sync_mirror(it.ctx.target, it.ctx.face); // an enters trigger's changed target (before its copies read it)
            }
            remove_item(g, id);
            for _ in 0..copies {
                run_copy(g, &t)?; // Camera copies resolve before the original (choosing targets anew)
            }
            if !countered {
                // --- card-models-2: the target it was aimed at as it went on the stack (or was changed to)
                match (&t.act, aimed) {
                    (TrigAct::Dsl { p, src, card, idx, ctx }, Some(a)) => {
                        if g.perm(a).on_bf {
                            let ctx = Box::new(crate::dsl::DslCtx { target: Some(a), ..(**ctx).clone() });
                            let act = TrigAct::Dsl { p: *p, src: *src, card: *card, idx: *idx, ctx };
                            call(g, &Trigger { act, ..t.clone() })?;
                        } // its only target is gone: it does nothing
                    }
                    _ => call(g, &t)?,
                }
            }
            if n > 0 && separate_entrants(sources[n], sources[n - 1]) {
                check_state(g)?; // as after a hook's trigger below (CR 704.3)
            }
            continue;
        }
        let prev = g.trig_current.replace(id);
        let flow_prev = g.player(t.controller).flow_src; // --- ai-flow: the source in force before it
        let r = call(g, &t); // its trigger_window takes the item: priority, then it resolves
        crate::t6stats::flow_source(g, t.controller, flow_prev);
        g.trig_current = prev;
        remove_item(g, id); // (if its guard failed this time, it no longer triggers)
        r?;
        if n > 0 && separate_entrants(sources[n], sources[n - 1]) {
            check_state(g)?; // separate triggers of one source (a token each): state-based actions between them (CR 704.3)
        }
    }
    Ok(())
}

/// A triggered ability's commit point (after its conditions, before its effect). While the engine probes pending
/// hooks it stops with `Stop::Probe`; while resolving a stack item for it, players get priority on it first; called
/// from engine code outside a batch, it gets its own round. True if it resolves. Python's `trigger_window`.
pub fn trigger_window(g: &mut Game, p: PlayerId, src: Option<PermId>, name: &str, imp: Option<f64>) -> Res<bool> {
    Ok(trigger_window_out(g, p, src, name, imp)?.0)
}

/// `trigger_window`, and the item as it left the stack: the permanent and the player its `ctx` named (a target a
/// responder changed while it waited), None when it never was on the stack
type Mirror = Option<(Option<PermId>, Option<PlayerId>)>;

fn trigger_window_out(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    name: &str,
    imp: Option<f64>,
) -> Res<(bool, Mirror)> {
    if g.trig_probe {
        g.trig_probe = false;
        return Err(Stop::Probe(Probe::at(p, src, name, imp.unwrap_or(3.0))));
    }
    let flow = src.and_then(|m| g.perm(m).cd); // --- ai-flow: the trigger's draws are its source's
    crate::t6stats::flow_source(g, p, flow);
    if let Some(cur) = g.trig_current.take() {
        if on_stack(g, cur) {
            // the window is the controller of the item, which is whoever controlled the ability as it triggered
            if let Some(it) = item(g, cur).filter(|it| it.controller != p) {
                let l = format!("{} [{name}]: window P{}, item P{}", src_name(g, src), p.0, it.controller.0);
                if let Some(a) = g.probe_audit.as_mut() {
                    a.ctl_mismatch.insert(l);
                }
            }
            let first = g.active.unwrap_or(p);
            priority(g, cur, first)?;
            let mirror = item(g, cur).map(|it| (it.ctx.target, it.ctx.face));
            if let Some(mut t) = item(g, cur).and_then(|it| it.ctx.trigger.clone()) {
                // a copy has the original's targets as they are now, a changed one included (CR 707.10)
                if let (Some(c), Some((perm, face))) = (t.choice.as_mut(), mirror) {
                    c.sync_mirror(perm, face);
                }
                for _ in 0..take_copies(g, cur) {
                    run_copy(g, &t)?; // each copy resolves before the original
                }
            }
            let countered = item(g, cur).is_some_and(|it| it.countered);
            remove_item(g, cur);
            return Ok((!countered, mirror));
        }
        return Ok((true, None));
    }
    if g.over || !abilities_answered(g, Some(p)) {
        return Ok((true, None));
    }
    let card = src.and_then(|m| g.perm(m).cd);
    let full = if src.is_some() { format!("{}: {name}", src_name(g, src)) } else { name.to_string() };
    let it = new_item(
        g,
        p,
        card,
        Ctx { source: src, ..Ctx::default() },
        "trigger",
        imp.unwrap_or(3.0),
        StackKind::Trigger,
        full,
    );
    Ok((stack_window(g, p, it)?, None))
}

// ------------------------------------------------------------------ targets and modes (CR 601.2c, 603.3c, 603.3d, 608.2b)
/// The commit point of a triggered ability that chooses targets or modes as it goes on the stack (a hook listed in
/// `impls::push_choice`): `trigger_window`, with the choice. `spec` says what can be chosen and `ai` is the AI's pick
/// (pure; `None` is the legacy "skip a bad mandatory target", honoured only while `!g.ttgt_full`). `None` comes back when
/// the hook must do nothing: the trigger has no legal choice (CR 603.3d), it was countered, or every target it chose is
/// illegal as it resolves (CR 608.2b). `Some(choice)` is what to do: the targets that are still legal.
///
/// It runs one of four ways:
/// 1. **Existence probe** (a probe, not the choose pass): pure. No legal choice: `Ok(None)`, with no `Stop::Probe`, so
///    the trigger is not put on the stack. Otherwise `Stop::Probe` with `chooses`.
/// 2. **Choose pass** (`choose_on`, at push after the person ordered their triggers): a person is asked; the AI's
///    `ai` is called; the result goes into `Probe::choice`.
/// 3. **Resolving, with a stored choice** (`Trigger::choice`, via `g.trig_choice`): the window (priority), then every
///    target is checked again. A copy of the trigger reads the same choice (CR 707.10).
/// 4. **Resolving, with none** (the first trigger on the no-response path, a hook that runs outside a batch, everything
///    while `!ttgt_full` on the no-response path): choose now, then as 3.
///
/// A converted hook calls this once per ability, asks no person before it and has no `cands.is_empty()` guard before it.
pub fn target_window(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    name: &str,
    imp: Option<f64>,
    spec: &Spec,
    ai: AiPick,
) -> Res<Option<TrigChoice>> {
    window_choosing(g, p, src, name, imp, spec, ai, None, None)
}

/// `target_window` for a "you may" ability with a target (Restoration Angel): the target is chosen at push and "you may"
/// is asked of a person at resolution, after the recheck (CR 608.2d); `None` comes back on no. For the AI the hook's own
/// code decides after the window.
#[allow(clippy::too_many_arguments)]
pub fn may_target_window(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    name: &str,
    imp: Option<f64>,
    spec: &Spec,
    ai: AiPick,
    prompt: &str,
) -> Res<Option<TrigChoice>> {
    window_choosing(g, p, src, name, imp, spec, ai, None, Some(prompt))
}

/// `target_window` for ability `ab` (0 to 7) of a hook with a window for each of its abilities
/// (`trigger_ability_window`). In the existence probe it records ability `ab` only when it has a legal choice (CR 603.3d,
/// per ability) and goes on to the next ability; in the choose pass and as it resolves, an ability the trigger does not
/// stand for (`Game::trig_abs`) returns `None` silently. Each of the per-ability items carries its own choice.
#[allow(clippy::too_many_arguments)]
pub fn ability_target_window(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    ab: u8,
    name: &str,
    imp: Option<f64>,
    spec: &Spec,
    ai: AiPick,
) -> Res<Option<TrigChoice>> {
    assert!(ab < 8, "an ability index is 0 to 7");
    window_choosing(g, p, src, name, imp, spec, ai, Some(ab), None)
}

/// `Spec::choose`, the AI's pick kept off the targets its other waiting items take for the same effect
fn choose_spread(g: &mut Game, p: PlayerId, name: &str, spec: &Spec, ai: AiPick, who: &str) -> Res<Option<TrigChoice>> {
    let key = crate::engine::choice::claim_of(name);
    let spread = |g: &Game| match key.as_deref() {
        Some(k) => crate::engine::choice::spread(g, p, k, &ai, TrigChoice::all_perms),
        None => ai(g),
    };
    let ch = spec.choose(g, p, &spread, who)?;
    Ok(ch.map(|c| TrigChoice { claim: key.map(|k| (p, k)), ..c }))
}

#[allow(clippy::too_many_arguments)]
fn window_choosing(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    name: &str,
    imp: Option<f64>,
    spec: &Spec,
    ai: AiPick,
    ab: Option<u8>,
    may: Option<&str>,
) -> Res<Option<TrigChoice>> {
    let colours = src.map_or(crate::cards::Colors::NONE, |s| colors_of(g, s));
    aimed(g, colours, |g| window_aimed(g, p, src, name, imp, spec, ai, ab, may))
}

/// `f` with the colours of the source whose targets are chosen and checked inside it (`choice::player_legal`)
fn aimed<T>(g: &mut Game, colours: crate::cards::Colors, f: impl FnOnce(&mut Game) -> T) -> T {
    let old = std::mem::replace(&mut g.targeting, colours);
    let r = f(g);
    g.targeting = old;
    r
}

#[allow(clippy::too_many_arguments)]
fn window_aimed(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    name: &str,
    imp: Option<f64>,
    spec: &Spec,
    ai: AiPick,
    ab: Option<u8>,
    may: Option<&str>,
) -> Res<Option<TrigChoice>> {
    let bit = ab.map_or(0, |a| 1u8 << a);
    if g.trig_probe {
        g.probe_chooses = true;
        let mine = g.trig_abs == 0 || g.trig_abs & bit != 0;
        if g.trig_choosing {
            // 2. the choose pass
            if ab.is_some() && !mine {
                return Ok(None); // another ability's item
            }
            let who = choose_label(g, src, name);
            let Some(ch) = choose_spread(g, p, name, spec, ai, &who)? else { return Ok(None) };
            g.trig_probe = false;
            if let Some(a) = g.probe_audit.as_mut() {
                a.choose_passes += 1;
            }
            let pr = Probe { chooses: true, choice: Some(Box::new(ch)), ..Probe::at(p, src, name, imp.unwrap_or(3.0)) };
            return Err(Stop::Probe(pr));
        }
        // 1. the existence probe
        if !spec.exists(g) {
            return Ok(None);
        }
        if ab.is_some() {
            g.probe_wins.push((bit, Probe { chooses: true, ..Probe::at(p, src, name, imp.unwrap_or(3.0)) }));
            return Ok(None); // the hook goes on to its next ability
        }
        g.trig_probe = false;
        return Err(Stop::Probe(Probe { chooses: true, ..Probe::at(p, src, name, imp.unwrap_or(3.0)) }));
    }
    if ab.is_some() && g.trig_abs != 0 && g.trig_abs & bit == 0 {
        return Ok(None); // an ability this trigger does not stand for
    }
    // 3 and 4: resolving
    let mut ch = match g.trig_choice.take() {
        Some(c) => *c,
        None => {
            if g.trig_current.is_some_and(|c| c != 0) {
                let label = format!("{} [{name}]", src_name(g, src));
                if let Some(a) = g.probe_audit.as_mut() {
                    a.late_choice.insert(label);
                }
            }
            let who = choose_label(g, src, name);
            match choose_spread(g, p, name, spec, ai, &who)? {
                Some(c) => c,
                None => return Ok(None), // CR 603.3d: no legal choice, no trigger
            }
        }
    };
    let (ok, mirror) = trigger_window_out(g, p, src, name, imp)?;
    if !ok {
        return Ok(None);
    }
    // a target a responder changed while the item waited (Redirect Lightning, Deflecting Swat) is the choice now; the
    // recheck below drops it if it is not legal
    if let Some((perm, face)) = mirror {
        ch.sync_mirror(perm, face);
    }
    let before = ch.targets.len();
    if !spec.recheck(g, &mut ch) {
        crate::glog!(g, "    {}: its targets are gone; it does nothing", src_name(g, src));
        if let Some(a) = g.probe_audit.as_mut() {
            a.fizzled += 1;
        }
        return Ok(None);
    }
    if ch.targets.len() < before
        && let Some(a) = g.probe_audit.as_mut()
    {
        a.partial += 1;
    }
    if let Some(prompt) = may
        && crate::human::is_human(g, p)
        && !crate::human::choices::yes_no(g, p, prompt)?
    {
        return Ok(None);
    }
    Ok(Some(ch))
}

/// The commit point of one ability of a hook that has several triggered abilities with an intervening "if" each
/// (Linvala, the Preserver; Keeper of the Accord): ability `ab` (0 to 7), a window of its own. In probe mode it notes
/// that ability `ab` reached its window and says `false` without stopping the probe, so the hook goes on to read the next
/// ability's condition at the same moment (CR 603.4); the probe is `Some` with every ability reached
/// (`Probe::abs`), and the stack path puts one trigger on the stack for each. As the hook resolves, the abilities its
/// trigger does not stand for (`Game::trig_abs`, `Trigger::abs`) are skipped without a window (a trigger made for one
/// ability, or a copy of it, runs only that one); the others are `trigger_window`.
/// A hook that calls this never calls `trigger_window`, and what it does between its abilities is pure; its window names
/// are static.
/// With `trig_abs == 0` outside a probe (the first trigger of a batch, run whole on the no-response path), the hook reads
/// every ability's intervening "if" before any ability's effect: the second ability's condition is read at its trigger
/// time, not after the first ability's effects and their nested triggers. Each ability still re-reads its own "if" after
/// its window.
pub fn trigger_ability_window(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    ab: u8,
    name: &str,
    imp: Option<f64>,
) -> Res<bool> {
    assert!(ab < 8, "an ability index is 0 to 7");
    let bit = 1u8 << ab;
    if g.trig_probe {
        g.probe_wins.push((bit, Probe::at(p, src, name, imp.unwrap_or(3.0))));
        return Ok(false);
    }
    if g.trig_abs != 0 && g.trig_abs & bit == 0 {
        return Ok(false);
    }
    trigger_window(g, p, src, name, imp)
}

/// `trigger_ability_window` for a "you may" ability: as `may_window_ask`, with the ability's own window
pub fn may_trigger_ability_window_ask(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    ab: u8,
    name: &str,
    imp: Option<f64>,
    prompt: &str,
) -> Res<bool> {
    let ok = trigger_ability_window(g, p, src, ab, name, imp)?;
    if !ok || !crate::human::is_human(g, p) {
        return Ok(ok);
    }
    crate::human::choices::yes_no(g, p, prompt)
}

/// `trigger_window` for a "you may" trigger. The window works as before (the table may respond, the trigger may be
/// countered); then, if it resolves and `p` is a person, they are asked yes/no and `false` comes back on no. For the
/// AI it is exactly `trigger_window` (the card code's own value test decides). The default question is
/// "<card>: <name>?"; use `may_window_ask` for a better one. The question comes at resolution, which is when Oracle
/// has you choose; each copy of a copied trigger asks again.
pub fn may_window(g: &mut Game, p: PlayerId, src: Option<PermId>, name: &str, imp: Option<f64>) -> Res<bool> {
    let prompt = format!("{}: {name}?", src_name(g, src));
    may_window_ask(g, p, src, name, imp, &prompt)
}

/// `may_window` with the question spelled out (start it with the card's name)
pub fn may_window_ask(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    name: &str,
    imp: Option<f64>,
    prompt: &str,
) -> Res<bool> {
    let ok = trigger_window(g, p, src, name, imp)?;
    if !ok || !crate::human::is_human(g, p) {
        return Ok(ok);
    }
    crate::human::choices::yes_no(g, p, prompt)
}

/// trigger_window for a trigger whose source is a card, not a permanent (a land's enter trigger)
pub fn trigger_window_card(g: &mut Game, p: PlayerId, cd: CardId, name: &str) -> Res<bool> {
    if g.trig_probe {
        g.trig_probe = false;
        return Err(Stop::Probe(Probe::at(p, None, name, 3.0)));
    }
    if g.trig_current.is_some() || g.over || !abilities_answered(g, Some(p)) {
        let r = trigger_window(g, p, None, name, None);
        crate::t6stats::flow_source(g, p, Some(cd)); // --- ai-flow: the card is the source (trigger_window has none)
        return r;
    }
    crate::t6stats::flow_source(g, p, Some(cd)); // --- ai-flow
    let full = format!("{}: {name}", g.db.get(cd).name);
    let it = new_item(g, p, Some(cd), Ctx::default(), "trigger", 3.0, StackKind::Trigger, full);
    stack_window(g, p, it)
}

/// A cast trigger that chooses its target as it goes on the stack (CR 601.2c, 603.3d, 608.2b) and has no source
/// permanent: Ulamog, the Infinite Gyre's "destroy target permanent", Artisan of Kozilek's "return target creature card".
/// `cardcode::self_cast` calls it from `on_cast`; that is not a queued hook, so `PUSH_CHOICE` and the choose pass do not
/// apply. The target is chosen first (a person is asked before anyone has priority), then the trigger is put on the
/// stack with the choice shown on its item and everyone gets priority, then every target is checked again. `None`: no
/// legal target (the trigger is not put on the stack), it was countered, or its targets are gone. `may`: a person is
/// asked yes or no after the recheck (CR 608.2d); the AI's own code decides.
#[allow(clippy::too_many_arguments)]
pub fn target_window_card(
    g: &mut Game,
    p: PlayerId,
    cd: CardId,
    name: &str,
    imp: Option<f64>,
    spec: &Spec,
    ai: AiPick,
    may: bool,
) -> Res<Option<TrigChoice>> {
    if g.trig_probe {
        g.trig_probe = false;
        return Err(Stop::Probe(Probe::at(p, None, name, imp.unwrap_or(3.0))));
    }
    // a spell cast while an outer hook's stored choice waits must not take it (`window_choosing` takes it)
    let prev = g.trig_choice.take();
    let colours = g.db.get(cd).colors;
    let r = aimed(g, colours, |g| target_window_card_inner(g, p, cd, name, imp, spec, ai, may));
    g.trig_choice = prev;
    r
}

#[allow(clippy::too_many_arguments)]
fn target_window_card_inner(
    g: &mut Game,
    p: PlayerId,
    cd: CardId,
    name: &str,
    imp: Option<f64>,
    spec: &Spec,
    ai: AiPick,
    may: bool,
) -> Res<Option<TrigChoice>> {
    let card_name = g.db.get(cd).name.to_string();
    let who = if g.probe_audit.is_some() { format!("{card_name} [{name}]") } else { String::new() };
    let Some(mut ch) = spec.choose(g, p, ai, &who)? else {
        crate::glog!(g, "    {card_name}: {name}: no legal target, it is not put on the stack");
        return Ok(None);
    };
    let (ok, mirror) = if g.over || !abilities_answered(g, Some(p)) {
        (true, None)
    } else if g.trig_current.is_some() {
        // as `trigger_window_card`: inside a trigger's own window the item is the one already on the stack
        let ok = trigger_window(g, p, None, name, imp)?;
        crate::t6stats::flow_source(g, p, Some(cd));
        (ok, None)
    } else {
        crate::t6stats::flow_source(g, p, Some(cd));
        let full = format!("{card_name}: {name} -> {}", ch.describe(g, p));
        let it = new_item(
            g,
            p,
            Some(cd),
            Ctx { target: ch.first_perm(), face: ch.first_player(), ..Ctx::default() },
            "trigger",
            imp.unwrap_or(3.0),
            StackKind::Trigger,
            full,
        );
        let out = stack_window_item(g, p, it)?;
        (!out.countered, Some((out.ctx.target, out.ctx.face)))
    };
    if !ok {
        return Ok(None);
    }
    if let Some((perm, face)) = mirror {
        ch.sync_mirror(perm, face); // a responder may have re-aimed it
    }
    if !spec.recheck(g, &mut ch) {
        crate::glog!(g, "    {card_name}: {name}: its targets are gone; it does nothing");
        return Ok(None);
    }
    if may && crate::human::is_human(g, p) {
        let prompt = format!("{card_name}: {name} ({})?", ch.describe(g, p));
        if !crate::human::choices::yes_no(g, p, &prompt)? {
            return Ok(None);
        }
    }
    Ok(Some(ch))
}

/// `may_window` for a trigger whose source is a card, not a permanent (Jocasta returning from the graveyard)
pub fn may_window_card(g: &mut Game, p: PlayerId, cd: CardId, name: &str, prompt: &str) -> Res<bool> {
    let ok = trigger_window_card(g, p, cd, name)?;
    if !ok || !crate::human::is_human(g, p) {
        return Ok(ok);
    }
    crate::human::choices::yes_no(g, p, prompt)
}

#[allow(clippy::too_many_arguments)]
fn new_item(
    g: &mut Game,
    p: PlayerId,
    card: Option<CardId>,
    ctx: Ctx,
    zone: Sym,
    imp: f64,
    kind: StackKind,
    name: String,
) -> StackItem {
    let id = g.stack_pushes + 1; // stack_window counts the push
    let aff = channel_stake(g, kind, card, &ctx);
    StackItem {
        id,
        controller: p,
        card,
        ctx,
        zone,
        imp,
        aff,
        generic: false,
        kind,
        name,
        passed: vec![],
        countered: false,
        countered_by: None,
    }
}

/// the channel abilities that are aimed at a permanent
const CHANNEL_AIMED: [&str; 5] = [
    "Boseiju, Who Endures",
    "Otawara, Soaring City",
    "Eiganjo, Seat of the Empire",
    "Colossal Skyturtle",
    "Touch the Spirit Realm",
];

/// a channel ability matters to the owner of its target by what that permanent is worth, as a removal spell aimed at
/// it does (`cast::spell_imp`): the AI answers it on that worth. Eiganjo's 4 damage matters only if it kills.
fn channel_stake(g: &Game, kind: StackKind, card: Option<CardId>, ctx: &Ctx) -> Vec<(PlayerId, f64)> {
    let (StackKind::Ability, Some(c), Some(t)) = (kind, card, ctx.target) else { return vec![] };
    let name = &*g.db.get(c).name;
    if !CHANNEL_AIMED.contains(&name)
        || !g.perm(t).on_bf
        || (name == "Eiganjo, Seat of the Empire" && g.is_creature(t) && crate::engine::values::etgh(g, t) > 4)
    {
        return vec![];
    }
    vec![(g.perm(t).owner, pval(g, t))]
}

/// A spell item for card c with a fresh id, as cast_card would make it (tests and card code that put a spell on the
/// stack by hand). Python's `StackItem(p, c, ctx, 'hand', imp, {})`.
pub fn spell_item(g: &mut Game, p: PlayerId, c: CardId, ctx: Ctx, imp: f64) -> StackItem {
    g.stack_pushes += 1;
    StackItem {
        id: g.stack_pushes,
        controller: p,
        card: Some(c),
        ctx,
        zone: "hand",
        imp,
        aff: vec![],
        generic: true,
        kind: StackKind::Spell,
        name: g.db.get(c).name.to_string(),
        passed: vec![],
        countered: false,
        countered_by: None,
    }
}

/// cards the AI uses to counter abilities
pub const ABILITY_ANSWERS: [&str; 2] = ["Tishana's Tidebinder", "Azorius Guildmage"];

/// flash cards the AI casts from its hand to counter an ability (Ertai Resurrected, Louisoix's Sacrifice), or to change
/// its target (--- card-models-2: Redirect Lightning)
pub const ABILITY_ANSWERS_HAND: [&str; 3] = ["Ertai Resurrected", "Louisoix's Sacrifice", "Redirect Lightning"];

/// Could anyone answer an ability of p's (a person at the table, or an opponent with an ability counter)? When nobody
/// could, an ability resolves without a round of priority, which keeps simulations fast.
pub fn abilities_answered(g: &Game, p: Option<PlayerId>) -> bool {
    if g.humans.any() || g.force_stack_path {
        return true;
    }
    // p's own copiers: Peter Parker's Camera, a Strionic Resonator, Rings of Brighthearth
    if p.is_some_and(|p| {
        camera_ready(g, p) || crate::impls::t12_brago_meren::resonator_ready(g, p) || !rings_of(g, p).is_empty()
    }) {
        return true;
    }
    g.players.iter().filter(|q| Some(q.id) != p && q.alive).any(|q| {
        q.hand.iter().any(|&c| {
            let n = &*g.db.get(c).name;
            ABILITY_ANSWERS.contains(&n) || ABILITY_ANSWERS_HAND.contains(&n)
        }) || q.perms.iter().any(|&m| {
            !g.perm(m).phased
                && g.perm(m).cd.is_some_and(|c| {
                    let n = &*g.db.get(c).name;
                    ABILITY_ANSWERS.contains(&n) || n == crate::human::abilities::STORMTAMER
                })
        })
    })
}

/// --- card-models-2: the AI copies its own activated ability with the Camera when the ability is worth this much
/// (`dsl::ability_worth`: a tutor is 3)
pub const CAMERA_WORTH: f64 = 3.0;

/// p has an untapped Peter Parker's Camera with a film counter left
pub fn camera_ready(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| {
        let x = g.perm(m);
        x.on_bf
            && !x.phased
            && !x.tapped
            && !x.neutered
            && &*x.name == "Peter Parker's Camera"
            && x.data.int(crate::state::DataKey::Counters) > 0
    })
}

/// the number of copies of trigger item `id` that resolved (they are used up)
fn take_copies(g: &mut Game, id: u32) -> usize {
    let n = g.trig_copies.iter().filter(|&&x| x == id).count();
    g.trig_copies.retain(|&x| x != id);
    n
}

/// `take_copies` for an activated ability that left the stack (`ability_window_ex` and its kin): the copies that
/// resolved are logged, one line each, as the caller carries them out
fn ability_copies(g: &mut Game, out: &StackItem) -> usize {
    let n = take_copies(g, out.id);
    for _ in 0..n {
        crate::glog!(g, "    the copy of {} resolves", out.name);
    }
    n
}

/// a copy of a triggered ability resolves: its hook runs again (no new stack window: it already had one)
fn run_copy(g: &mut Game, t: &Trigger) -> Res {
    let prev = g.trig_current.replace(0); // id 0 is never on the stack: trigger_window just says "resolved"
    let r = call(g, t);
    g.trig_current = prev;
    r
}

/// --- card-models-2: can stack item `it` be copied: a triggered ability the engine can run again (its `Trigger`), or
/// an activated ability of the ability language (`ctx.dsl_ab`, put there by `ability_window_ex`, whose caller resolves
/// the copies)
pub fn copyable(it: &StackItem) -> bool {
    match it.kind {
        StackKind::Trigger => it.ctx.trigger.is_some(),
        StackKind::Ability => it.ctx.dsl_ab.is_some() || it.ctx.copy_worth.is_some(),
        StackKind::Spell => false,
    }
}

/// q copies the triggered or activated ability of theirs on top of the stack (item `id`, `copyable`): the copy goes
/// on the stack above it, players may respond (counter it), and if it resolves the effect runs once more before the
/// original resolves.
/// True if the copy resolved. The copy cannot be copied again.
pub fn copy_trigger(g: &mut Game, q: PlayerId, id: u32) -> Res<bool> {
    copy_item(g, q, id, false)
}

/// `copy_trigger`; with `any`, any activated ability on the stack (Rings of Brighthearth: the caller resolves the copies)
fn copy_item(g: &mut Game, q: PlayerId, id: u32, any: bool) -> Res<bool> {
    let Some(orig) = item(g, id).cloned() else { return Ok(false) };
    if !(copyable(&orig) || any && orig.kind == StackKind::Ability) {
        return Ok(false);
    }
    let mut cp = orig;
    cp.id = g.stack_pushes + 1; // stack_window counts the push
    cp.name = format!("copy of {}", cp.name);
    cp.ctx.trigger = None;
    cp.ctx.dsl_ab = None; // the copy cannot be copied again
    cp.ctx.copy_worth = None;
    cp.ctx.target = None; // its targets are chosen anew as it resolves
    cp.passed = vec![];
    cp.countered = false;
    cp.controller = q;
    if stack_window(g, q, cp)? {
        g.trig_copies.push(id);
        return Ok(true);
    }
    Ok(false)
}

// ------------------------------------------------------------------ priority
/// p paid the cost of an activated ability of src: it goes on the stack and players get priority. True if it
/// resolves (the caller then applies its effect, even if src is gone by then), false if it was countered.
///
/// **Not for an ability a person can activate** (model-gaps-b2): a person's Rings of Brighthearth and Peter Parker's
/// Camera copy only abilities whose caller carries out the copies, and this one gives the caller no copies. Use
/// `ability_run` / `ability_run_w` (the effect in a closure, run once for each copy that resolved and then for the
/// ability itself); they are this function for anyone else. `tests/practice_rings_probe.rs` fails for a person ability
/// that goes through this one.
pub fn ability_window(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    name: &str,
    imp: Option<f64>,
    target: Option<Aim>,
) -> Res<bool> {
    let flow = src.and_then(|m| g.perm(m).cd); // --- ai-flow: the ability's draws are its source's
    crate::t6stats::flow_source(g, p, flow);
    // Tier 6: an activation that works on a piece of a modeled line is a win step the table may answer
    if let Some(m) = src
        && crate::impls::combos::normal_play_window(g, p, m)?
    {
        return Ok(false);
    }
    if g.over || !abilities_answered(g, Some(p)) {
        return Ok(true);
    }
    let imp = imp.unwrap_or_else(|| 3.0 + src.filter(|&m| g.perm(m).on_bf).map_or(0.0, |m| 0.5 * pval(g, m)));
    let card = src.and_then(|m| g.perm(m).cd);
    let full = format!("{}: {name}", src_name(g, src));
    let ctx = Aim::ctx(&target, src);
    let at = ctx.target;
    let it = new_item(g, p, card, ctx, "ability", imp, StackKind::Ability, full);
    let (resolves, now) = window_aim(g, p, it)?;
    let now = Aim::read_back(target, now.or(at));
    Ok(resolves && !target_lost(g, p, src, card, now))
}

/// the target of an activated ability on the stack, as the card code that carries the ability out holds it: written
/// back when it is changed there (Spellskite, Return the Favor: CR 115.7), to a permanent the card's rule allows
pub struct Aim<'a> {
    at: &'a mut PermId,
    ok: AimRule,
}

/// `Aim` for a permanent the ability's effect reads from inside a closure (`ability_run`)
pub struct AimCell<'a> {
    at: &'a Cell<PermId>,
    ok: AimRule,
}

pub fn aim<'a>(at: &'a mut PermId, ok: impl Fn(&Game, PermId) -> bool + Send + Sync + 'static) -> Option<Aim<'a>> {
    Some(Aim { at, ok: AimRule { ok: std::sync::Arc::new(ok), more: false, each: false, any: false, numbered: None } })
}

pub fn aim_cell<'a>(
    at: &'a Cell<PermId>,
    ok: impl Fn(&Game, PermId) -> bool + Send + Sync + 'static,
) -> Option<AimCell<'a>> {
    Some(AimCell {
        at,
        ok: AimRule { ok: std::sync::Arc::new(ok), more: false, each: false, any: false, numbered: None },
    })
}

impl AimCell<'_> {
    pub fn one_of_more(mut self) -> Self {
        self.ok.more = true;
        self
    }

    /// more targets, each acted on alone (`AimRule::each`)
    pub fn each_of_more(mut self) -> Self {
        (self.ok.more, self.ok.each) = (true, true);
        self
    }
}

/// the words "any target": creatures and planeswalkers, and players
pub fn any_target() -> AimRule {
    AimRule { ok: std::sync::Arc::new(rule::creature_or_walker), more: false, each: false, any: true, numbered: None }
}

impl Aim<'_> {
    /// this ability has another target beside this one
    pub fn one_of_more(mut self) -> Self {
        self.ok.more = true;
        self
    }

    fn ctx(a: &Option<Self>, source: Option<PermId>) -> Ctx {
        let target = a.as_ref().map(|a| *a.at);
        Ctx { source, target, aim_rule: a.as_ref().map(|a| a.ok.clone()), ..Ctx::default() }
    }

    fn read_back(a: Option<Self>, now: Option<PermId>) -> Option<PermId> {
        if let (Some(a), Some(n)) = (a, now) {
            *a.at = n;
        }
        now
    }
}

/// the restrictions most abilities have on their target: (game, the permanent)
pub mod rule {
    use super::{Game, PermId, PlayerId};
    use crate::cards::Types;
    use crate::engine::values::{is_artifact_perm, ptypes};

    pub fn permanent(_g: &Game, _n: PermId) -> bool {
        true
    }
    /// the ability targets nothing: what it was given is its source or what it copies
    pub fn untargeted(_g: &Game, _n: PermId) -> bool {
        false
    }
    pub fn creature(g: &Game, n: PermId) -> bool {
        g.is_creature(n)
    }
    /// "attacking or blocking creature"
    pub fn combatant(g: &Game, n: PermId) -> bool {
        g.is_creature(n) && (g.in_combat.contains(&n) || g.blocking.contains(&n))
    }
    pub fn creature_or_walker(g: &Game, n: PermId) -> bool {
        g.is_creature(n) || ptypes(g, n).has(Types::PLANESWALKER)
    }
    pub fn artifact(g: &Game, n: PermId) -> bool {
        is_artifact_perm(g, n)
    }
    pub fn artifact_or_creature(g: &Game, n: PermId) -> bool {
        g.is_creature(n) || is_artifact_perm(g, n)
    }
    pub fn artifact_or_enchantment(g: &Game, n: PermId) -> bool {
        is_artifact_perm(g, n) || ptypes(g, n).has(Types::ENCHANTMENT)
    }
    pub fn nonland(g: &Game, n: PermId) -> bool {
        !ptypes(g, n).has(Types::LAND)
    }
    /// "creature you control"
    pub fn yours(p: PlayerId) -> impl Fn(&Game, PermId) -> bool + Send + Sync + 'static {
        move |g, n| g.is_creature(n) && g.perm(n).owner == p
    }
    /// "another target creature (you control)": not `src`
    pub fn other(src: PermId) -> impl Fn(&Game, PermId) -> bool + Send + Sync + 'static {
        move |g, n| g.is_creature(n) && n != src
    }
    /// one of the permanents the ability could be aimed at when it was activated
    pub fn among(cands: &[PermId]) -> impl Fn(&Game, PermId) -> bool + Send + Sync + 'static {
        let cands = cands.to_vec();
        move |_, n| cands.contains(&n)
    }
}

/// every permanent the target of the ability `it` on the stack may be changed to
pub fn ability_new_targets(g: &Game, it: &StackItem) -> Vec<PermId> {
    let perms = g.players.iter().filter(|q| q.alive);
    let mut all: Vec<PermId> = perms.flat_map(|q| q.perms.iter().chain(q.lands.iter()).copied()).collect();
    all.dedup();
    all.retain(|&n| ability_may_retarget(g, it, n));
    all
}

/// every new target the ability `it` on the stack could be given: those permanents, and the players its words take
pub fn ability_new_all(g: &Game, it: &StackItem) -> Vec<crate::human::Target> {
    use crate::human::Target;
    let mut out: Vec<Target> = ability_new_targets(g, it).into_iter().map(Target::Perm).collect();
    if let Some((cd, idx)) = it.ctx.dsl_ab
        && let Some(s) = crate::dsl::ability_slot(g, cd, idx)
    {
        let (p, src) = (it.controller, it.ctx.source);
        let qs = g.players.iter().map(|q| q.id);
        let qs = qs.filter(|&q| it.ctx.face != Some(q) && crate::dsl::slot_takes_player(g, p, &s, q, src, None));
        out.extend(qs.map(Target::Player));
    }
    if it.ctx.aim_rule.as_ref().is_some_and(|r| r.any) {
        let qs = target_players(g, it.controller, aim_colors(g, it.ctx.source, it.card));
        out.extend(qs.into_iter().filter(|&q| it.ctx.face != Some(q)).map(Target::Player));
    }
    out
}

/// the colours of an ability's source (`cd`: the card, when the source is no permanent)
pub(crate) fn aim_colors(g: &Game, src: Option<PermId>, cd: Option<CardId>) -> crate::cards::Colors {
    match (src, cd) {
        (Some(m), _) => crate::engine::values::colors_of(g, m),
        (None, Some(c)) => g.db.get(c).colors,
        (None, None) => crate::cards::Colors::NONE,
    }
}

/// may the one target of the ability `it` on the stack be changed to permanent `n`? An ability of the ability language
/// is asked its own restriction (`dsl::retarget_ok`), card code the rule it gave with its target (`Aim`); an item made
/// with neither takes a permanent of the same kind (a creature for a creature)
pub fn ability_may_retarget(g: &Game, it: &StackItem, n: PermId) -> bool {
    if it.ctx.dsl_ab.is_some() {
        return crate::dsl::retarget_ok(g, it, n);
    }
    let x = g.perm(n);
    if Some(n) == it.ctx.target || !x.on_bf || x.phased {
        return false;
    }
    let fits = match (&it.ctx.aim_rule, it.ctx.target) {
        (Some(r), old) => {
            // (`target` is the one being replaced: found among the others, it is one of them, else the first)
            let at = old.and_then(|o| it.ctx.perms.iter().position(|&m| m == o)).map_or(0, |i| i + 1);
            let fits =
                |f: &std::sync::Arc<crate::state::AimNumbered>| it.ctx.division.get(at).is_none_or(|&k| f(g, k, n));
            (old.is_some() || r.any && it.ctx.face.is_some()) && (r.ok)(g, n) && r.numbered.as_ref().is_none_or(fits)
        }
        (None, Some(old)) => g.is_creature(n) == g.is_creature(old),
        (None, None) => false,
    };
    fits && crate::engine::values::may_target(g, it.controller, aim_colors(g, it.ctx.source, it.card), n)
}

/// CR 608.2b: the one target of an ability of `src` (or card `cd`) can no longer be targeted as it resolves (hexproof,
/// shroud, protection, phased out), so it does nothing. (A source that names itself does not target.)
fn target_lost(g: &Game, p: PlayerId, src: Option<PermId>, cd: Option<CardId>, target: Option<PermId>) -> bool {
    let colors = aim_colors(g, src, cd);
    target.is_some_and(|t| Some(t) != src && g.perm(t).on_bf && !crate::engine::values::may_target(g, p, colors, t))
}

/// The persons' window before a shortcut (a combo line carried out as a loop, CR 732.2a): the loop's ability, from
/// `src`, waits on the stack and each person among p's opponents, in turn order, has priority on it with whatever they
/// hold. The AI answers such a loop in its own code (`combos::interrupted`), so it is given no window here. True: a
/// person countered the ability (the caller still has to look at the board again).
pub fn persons_window(g: &mut Game, p: PlayerId, src: PermId, name: &str) -> Res<bool> {
    let persons: Vec<PlayerId> =
        g.after(p).filter(|&q| q != p && g.player(q).alive && crate::human::is_human(g, q)).collect();
    if persons.is_empty() || g.over {
        return Ok(false);
    }
    let card = g.perm(src).cd;
    let full = format!("{}: {name}", src_name(g, Some(src)));
    let ctx = Ctx { source: Some(src), ..Ctx::default() };
    let it = new_item(g, p, card, ctx, "ability", 9.0, StackKind::Ability, full);
    let id = it.id;
    g.stack_pushes = g.stack_pushes.max(id);
    g.stack.push(it);
    let mut r = Ok(());
    'window: for &q in persons.iter() {
        if g.over || !g.player(q).alive || !on_stack(g, id) || item_countered(g, id) {
            break 'window;
        }
        r = crate::human::human::loop_priority(g, q);
        if r.is_err() {
            break;
        }
        crate::engine::zones::note_passed(g, q);
    }
    let countered = item_countered(g, id);
    remove_item(g, id);
    r?;
    Ok(countered)
}

/// --- card-models-2: how an ability put on the stack by `ability_window_ex` left it
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AbilityRes {
    /// it was not countered: the caller applies its effect
    pub resolves: bool,
    /// its single target as it resolves (changed on the stack by Redirect Lightning), as given if it had none
    pub target: Option<PermId>,
    /// the player it targets as it resolves
    pub face: Option<PlayerId>,
    /// copies of it that resolved before it (Peter Parker's Camera): the caller applies the effect once for each
    /// first, choosing new targets
    pub copies: usize,
}

/// --- card-models-2: `ability_window` for an ability the caller can resolve again and re-aim: `ctx` carries its
/// single `target` and `dsl_ab` (the ability language's abilities: `dsl::activate`, `dsl::use_loyalty`). While it is
/// on the stack its target may be changed and it may be copied; the result says how it left.
pub fn ability_window_ex(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    name: &str,
    imp: Option<f64>,
    ctx: Ctx,
) -> Res<AbilityRes> {
    let target = ctx.target;
    let flow = src.and_then(|m| g.perm(m).cd);
    crate::t6stats::flow_source(g, p, flow);
    if let Some(m) = src
        && crate::impls::combos::normal_play_window(g, p, m)?
    {
        return Ok(AbilityRes { resolves: false, target, face: ctx.face, copies: 0 });
    }
    if g.over || !abilities_answered(g, Some(p)) {
        return Ok(AbilityRes { resolves: true, target, face: ctx.face, copies: 0 });
    }
    let imp = imp.unwrap_or_else(|| 3.0 + src.filter(|&m| g.perm(m).on_bf).map_or(0.0, |m| 0.5 * pval(g, m)));
    let card = src.and_then(|m| g.perm(m).cd);
    let full = format!("{}: {name}", src_name(g, src));
    let ctx = Ctx { source: src, ..ctx };
    let it = new_item(g, p, card, ctx, "ability", imp, StackKind::Ability, full);
    let out = window_item(g, p, it, true)?; // Rings of Brighthearth may copy it
    let copies = ability_copies(g, &out);
    let each = out.ctx.aim_rule.as_ref().is_some_and(|r| r.each);
    let resolves = !out.countered && (each || !target_lost(g, p, src, card, out.ctx.target));
    Ok(AbilityRes { resolves, target: out.ctx.target, face: out.ctx.face, copies })
}

/// ability_window for an ability whose source is a card, not a permanent (a land's ability, a card in hand or the
/// graveyard): Python's `ability_window(g, p, L.cd, ...)`. Not for a person's ability either: see `ability_window`
/// (`ability_run` with `src` None and `cd` Some).
pub fn ability_window_card(
    g: &mut Game,
    p: PlayerId,
    cd: CardId,
    name: &str,
    imp: Option<f64>,
    target: Option<Aim>,
) -> Res<bool> {
    crate::t6stats::flow_source(g, p, Some(cd)); // --- ai-flow
    if g.over || !abilities_answered(g, Some(p)) {
        return Ok(true);
    }
    let full = format!("{}: {name}", g.db.get(cd).name);
    let ctx = Aim::ctx(&target, None);
    let at = ctx.target;
    let it = new_item(g, p, Some(cd), ctx, "ability", imp.unwrap_or(3.0), StackKind::Ability, full);
    let (resolves, now) = window_aim(g, p, it)?;
    let now = Aim::read_back(target, now.or(at));
    Ok(resolves && !target_lost(g, p, None, Some(cd), now))
}

// ------------------------------------------------------------------ Rings of Brighthearth (practice mode)
thread_local! {
    /// a preset answer to Rings' "pay {2} to copy it?" for a run of activations (Ballista pinging N times, Staff
    /// drawing N cards): asked once by the caller, not for each activation
    static RINGS_AUTO: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// run `f` with Rings' question answered in advance (`Some(false)`: never copy; `Some(true)`: copy whenever {2} can be
/// paid); `None` asks each time
pub fn with_rings_auto<T>(answer: Option<bool>, f: impl FnOnce() -> T) -> T {
    let prev = RINGS_AUTO.with(|c| c.replace(answer));
    let r = f();
    RINGS_AUTO.with(|c| c.set(prev));
    r
}

/// a preset Rings answer is in force (`with_rings_auto`)
pub fn rings_auto_set() -> bool {
    RINGS_AUTO.with(|c| c.get()).is_some()
}

/// the Rings of Brighthearth p controls: on the battlefield, not phased out
pub fn rings_of(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && !x.neutered && &*x.name == "Rings of Brighthearth"
        })
        .collect()
}

/// does the AI pay {2} to copy its ability `it`? Where the copy is carried out (`copyable`), for a loyalty ability or
/// one worth a Camera copy (`CAMERA_WORTH`). The AI's copy has the original's targets (the ability language's picks
/// anew, the same way), so a loyalty or compiled ability aimed at a permanent or a card is not copied: the copy would
/// leave the original nothing to do. With no such target (none, or a player) the effect is added a second time
fn ai_rings_wants(g: &Game, p: PlayerId, it: &StackItem) -> bool {
    let aimed = it.ctx.target.is_some() || !it.ctx.perms.is_empty() || !it.ctx.cards.is_empty();
    let again = !aimed
        && (it.ctx.source.is_some_and(|m| g.perm(m).loyalty.is_some())
            || it.ctx.dsl_ab.is_some_and(|(cd, idx)| crate::dsl::ability_worth(g, p, cd, idx) >= CAMERA_WORTH));
    copyable(it) && (again || it.ctx.copy_worth.is_some_and(|w| w >= CAMERA_WORTH))
}

/// "Whenever you activate an ability, if it isn't a mana ability, you may pay {2}. If you do, copy that ability."
/// Each of p's Rings asks once for ability item `id` (just put on the stack). The trigger is on the stack (the table
/// may answer it); the copy goes above the ability, and a copy that resolves is counted in `trig_copies`, for the
/// caller to carry out first.
fn rings_offer(g: &mut Game, p: PlayerId, id: u32) -> Res<()> {
    for r in rings_of(g, p) {
        let Some(it) = item(g, id).cloned() else { return Ok(()) };
        if it.countered || it.kind != StackKind::Ability || !g.perm(r).on_bf || g.perm(r).phased {
            return Ok(());
        }
        if crate::human::is_human(g, p) {
            let prompt = match RINGS_AUTO.with(|c| c.get()) {
                Some(false) => continue,
                Some(true) => None,
                None => Some(format!("Rings of Brighthearth: pay {{2}} to copy {}?", it.name)),
            };
            if !crate::human::mana::pay_tax_ask(g, p, 2, "Rings of Brighthearth", prompt)?.ok() {
                continue;
            }
        } else {
            // (the AI pays whenever it can, with its own payment)
            if !ai_rings_wants(g, p, &it)
                || !crate::engine::mana::can_pay(g, p, 2, "", false)
                || !crate::engine::mana::pay(g, p, 2, "", false)?.ok()
            {
                return Ok(());
            }
            crate::glog!(g, "    {} pays {{2}} for Rings of Brighthearth", g.player(p).name);
        }
        let saved = g.trig_current.take(); // this is a new trigger, not the one being resolved
        let ok = trigger_window(g, p, Some(r), &format!("copy {}", it.name), Some(3.0));
        g.trig_current = saved;
        if ok? && on_stack(g, id) && !item_countered(g, id) {
            crate::glog!(g, "    Rings of Brighthearth copies {}", it.name);
            copy_item(g, p, id, true)?;
        }
    }
    Ok(())
}

/// `ability_window_card` for the person's ability whose source is a card, its caller carrying out the Rings of
/// Brighthearth copies: the result is whether it resolves, and how many copies resolved before it. Anyone else gets
/// `ability_window_card` as is.
pub fn ability_window_card_rc(
    g: &mut Game,
    p: PlayerId,
    cd: CardId,
    name: &str,
    imp: Option<f64>,
    target: Option<Aim>,
) -> Res<(bool, usize)> {
    if !crate::human::is_human(g, p) {
        return Ok((ability_window_card(g, p, cd, name, imp, target)?, 0));
    }
    crate::t6stats::flow_source(g, p, Some(cd));
    if g.over {
        return Ok((true, 0));
    }
    let full = format!("{}: {name}", g.db.get(cd).name);
    let ctx = Aim::ctx(&target, None);
    let it = new_item(g, p, Some(cd), ctx, "ability", imp.unwrap_or(3.0), StackKind::Ability, full);
    let out = window_item(g, p, it, true)?;
    let now = Aim::read_back(target, out.ctx.target);
    Ok((!out.countered && !target_lost(g, p, None, Some(cd), now), ability_copies(g, &out)))
}

/// An activated ability of the person's (cost paid) put on the stack and carried out: `eff` runs once for each
/// Rings of Brighthearth copy that resolves, then once more if the ability itself was not countered. The copies
/// resolve first and even when the original is countered (they are separate objects). `eff` chooses its targets as it
/// runs, so a copy may take new ones. True if the original resolved. `src` None: the ability's source is the card `cd`.
/// A Peter Parker's Camera can copy it too (a person's choice; the AI never does, its worth to it is 0).
#[allow(clippy::too_many_arguments)]
pub fn ability_run(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    cd: Option<CardId>,
    name: &str,
    imp: Option<f64>,
    target: Option<AimCell>,
    mut eff: impl FnMut(&mut Game) -> Res,
) -> Res<bool> {
    ability_run_w(g, p, src, cd, name, imp, target, 0.0, |g, _| eff(g))
}

/// `ability_window_ex` for an ability whose source is a card, not a permanent (a land's ability, a card in hand)
pub fn ability_window_card_ex(
    g: &mut Game,
    p: PlayerId,
    cd: CardId,
    name: &str,
    imp: Option<f64>,
    ctx: Ctx,
) -> Res<AbilityRes> {
    let target = ctx.target;
    crate::t6stats::flow_source(g, p, Some(cd));
    if g.over || !abilities_answered(g, Some(p)) {
        return Ok(AbilityRes { resolves: true, target, face: ctx.face, copies: 0 });
    }
    let full = format!("{}: {name}", g.db.get(cd).name);
    let it = new_item(g, p, Some(cd), ctx, "ability", imp.unwrap_or(3.0), StackKind::Ability, full);
    let out = window_item(g, p, it, true)?;
    let copies = ability_copies(g, &out);
    let resolves = !out.countered && !target_lost(g, p, None, Some(cd), out.ctx.target);
    Ok(AbilityRes { resolves, target: out.ctx.target, face: out.ctx.face, copies })
}

/// --- model-gaps-a3: a hand-written activated ability (card code) whose cost is already paid, split from its effect:
/// `eff(g, is_copy)` is the effect alone, run once for every copy that resolved first (Peter Parker's Camera, Rings of
/// Brighthearth: no cost is paid again, and `eff` chooses its targets anew) and then once for the ability itself if it
/// was not countered. `worth` is what a Camera copy is worth to the AI (`CAMERA_WORTH` and up: it copies; 0: never).
/// True if the original resolved. `src` None: the source is the card `cd` (a land, a card in hand).
#[allow(clippy::too_many_arguments)]
pub fn ability_run_w(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    cd: Option<CardId>,
    name: &str,
    imp: Option<f64>,
    target: Option<AimCell>,
    worth: f64,
    mut eff: impl FnMut(&mut Game, bool) -> Res,
) -> Res<bool> {
    let at = target.as_ref().map(|a| a.at.get());
    let rule = target.as_ref().map(|a| a.ok.clone());
    let ctx = Ctx { target: at, aim_rule: rule, copy_worth: Some(worth), ..Ctx::default() };
    let r = match (src, cd) {
        (None, Some(cd)) => ability_window_card_ex(g, p, cd, name, imp, ctx)?,
        _ => ability_window_ex(g, p, src, name, imp, ctx)?,
    };
    for _ in 0..r.copies {
        eff(g, true)?;
        crate::impls::kr_weaponry::boundary(g)?; // a Weaponry pump that ended is cleaned up before anyone gets priority
    }
    if r.copies > 0 && r.resolves {
        crate::human::human::copies_priority(g, p, name)?;
    }
    if r.resolves {
        if let (Some(a), Some(n)) = (&target, r.target) {
            a.at.set(n); // (changed on the stack: the effect reads it)
        }
        eff(g, false)?;
        crate::impls::kr_weaponry::boundary(g)?;
    }
    Ok(r.resolves)
}

/// those of `targets` that an ability of p's, from a source of these colours, may still target: still there, and taken
/// by its words
pub(crate) fn still_aimable(
    g: &Game,
    p: PlayerId,
    colors: crate::cards::Colors,
    rule: &AimRule,
    targets: &[Target],
) -> Vec<Target> {
    let ok = |t: &Target| match *t {
        Target::Perm(m) => (rule.ok)(g, m) && crate::engine::values::may_target(g, p, colors, m),
        Target::Player(q) => rule.any && may_target_player(g, p, q, colors),
    };
    targets.iter().copied().filter(ok).collect()
}

/// An activated ability of card code (cost paid) that announces its targets (CR 602.2b), permanents and players, on
/// its stack item, where they can be changed (CR 115.7). `rule.ok`: the permanents its words take; `rule.any`: players
/// too. `eff` runs with the targets as they are then, once for each copy that resolved (`true`: the copy may choose
/// anew) and then for the ability, each time with those still legal then; with none of them left it does nothing
/// (CR 608.2b). `src` None: the source is gone, `cd` its card.
#[allow(clippy::too_many_arguments)]
pub fn ability_run_at(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    cd: Option<CardId>,
    name: &str,
    imp: Option<f64>,
    targets: &[Target],
    rule: AimRule,
    eff: impl FnMut(&mut Game, &[Target], bool) -> Res,
) -> Res<bool> {
    ability_run_aimed(g, p, src, cd, name, imp, targets, rule, false, vec![], eff)
}

/// `ability_run_at`; `reaims`: a copy chooses its targets anew inside `eff`, so it runs with none of the old ones left
#[allow(clippy::too_many_arguments)]
pub(crate) fn ability_run_aimed(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    cd: Option<CardId>,
    name: &str,
    imp: Option<f64>,
    targets: &[Target],
    rule: AimRule,
    reaims: bool,
    division: Vec<i32>,
    mut eff: impl FnMut(&mut Game, &[Target], bool) -> Res,
) -> Res<bool> {
    let perms = targets.iter().filter_map(|&t| if let Target::Perm(m) = t { Some(m) } else { None });
    let players = targets.iter().filter_map(|&t| if let Target::Player(q) = t { Some(q) } else { None });
    let (mut perms, mut players): (Vec<PermId>, Vec<PlayerId>) = (perms.collect(), players.collect());
    let target = (!perms.is_empty()).then(|| perms.remove(0));
    let face = (!players.is_empty()).then(|| players.remove(0));
    let ctx = Ctx {
        source: src,
        target,
        face,
        perms,
        faces: players,
        aim_rule: Some(rule.clone()),
        copy_worth: Some(0.0),
        division: division.clone(),
        ..Ctx::default()
    };
    crate::t6stats::flow_source(g, p, src.and_then(|m| g.perm(m).cd).or(cd));
    if let Some(m) = src
        && crate::impls::combos::normal_play_window(g, p, m)?
    {
        return Ok(false);
    }
    let out = if g.over || !abilities_answered(g, Some(p)) {
        None
    } else {
        let imp = imp.unwrap_or_else(|| 3.0 + src.filter(|&m| g.perm(m).on_bf).map_or(0.0, |m| 0.5 * pval(g, m)));
        let card = src.and_then(|m| g.perm(m).cd).or(cd);
        let full = match src {
            Some(_) => format!("{}: {name}", src_name(g, src)),
            None => format!("{}: {name}", card.map_or("", |c| &*g.db.get(c).name)),
        };
        let it = new_item(g, p, card, ctx, "ability", imp, StackKind::Ability, full);
        Some(window_item(g, p, it, true)?)
    };
    let (copies, countered) = out.as_ref().map_or((0, false), |o| (ability_copies(g, o), o.countered));
    // (a copy resolves first: its targets are checked as it does, one copy at a time)
    let colors = aim_colors(g, src, cd);
    let gone = |g: &mut Game| crate::glog!(g, "    {name}: no target can be targeted any more: it does nothing");
    for _ in 0..copies {
        let legal = still_aimable(g, p, colors, &rule, targets);
        if legal.is_empty() && !targets.is_empty() && !reaims {
            gone(g);
            continue;
        }
        g.aim_split = targets.iter().copied().zip(division.iter().copied()).collect();
        eff(g, &legal, true)?;
        crate::impls::kr_weaponry::boundary(g)?;
    }
    if copies > 0 && !countered {
        crate::human::human::copies_priority(g, p, name)?;
    }
    if countered {
        return Ok(false);
    }
    let now: Vec<Target> = match &out {
        Some(o) => (o.ctx.target.iter().chain(&o.ctx.perms).map(|&m| Target::Perm(m)))
            .chain(o.ctx.face.iter().chain(&o.ctx.faces).map(|&q| Target::Player(q)))
            .collect(),
        None => targets.to_vec(),
    };
    let legal = still_aimable(g, p, colors, &rule, &now);
    if legal.is_empty() && !targets.is_empty() {
        gone(g);
    } else {
        // (a target changed on the stack keeps the share of the one it replaced, CR 115.7d)
        g.aim_split = now.iter().copied().zip(division.iter().copied()).collect();
        eff(g, &legal, false)?;
        g.aim_split.clear();
    }
    crate::impls::kr_weaponry::boundary(g)?;
    Ok(true)
}

/// an activated ability of card code (cost paid) whose targets are cards in graveyards, each with its owner: they are
/// announced on its stack item (CR 602.2b, `Ctx::cards`), and `eff` gets those still there, once for each copy that
/// resolved and then for the ability; with none of them left it does nothing (CR 608.2b)
pub fn ability_run_cards(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    cd: Option<CardId>,
    name: &str,
    targets: &[(CardId, PlayerId)],
    mut eff: impl FnMut(&mut Game, &[(CardId, PlayerId)], bool) -> Res,
) -> Res<bool> {
    let ctx = Ctx {
        source: src,
        cards: targets.iter().map(|x| x.0).collect(),
        rean_src: targets.first().map(|x| x.1),
        copy_worth: Some(0.0),
        ..Ctx::default()
    };
    crate::t6stats::flow_source(g, p, src.and_then(|m| g.perm(m).cd).or(cd));
    if let Some(m) = src
        && crate::impls::combos::normal_play_window(g, p, m)?
    {
        return Ok(false);
    }
    let out = if g.over || !abilities_answered(g, Some(p)) {
        None
    } else {
        let imp = 3.0 + src.filter(|&m| g.perm(m).on_bf).map_or(0.0, |m| 0.5 * pval(g, m));
        let card = src.and_then(|m| g.perm(m).cd).or(cd);
        let full = match src {
            Some(_) => format!("{}: {name}", src_name(g, src)),
            None => format!("{}: {name}", card.map_or("", |c| &*g.db.get(c).name)),
        };
        let it = new_item(g, p, card, ctx, "ability", imp, StackKind::Ability, full);
        Some(window_item(g, p, it, true)?)
    };
    let (copies, countered) = out.as_ref().map_or((0, false), |o| (ability_copies(g, o), o.countered));
    let there = |g: &Game| -> Vec<(CardId, PlayerId)> {
        targets.iter().copied().filter(|x| g.player(x.1).gy.contains(&x.0)).collect()
    };
    let gone = |g: &mut Game| crate::glog!(g, "    {name}: no target is in a graveyard any more: it does nothing");
    for _ in 0..copies {
        let legal = there(g);
        if legal.is_empty() && !targets.is_empty() {
            gone(g);
            continue;
        }
        eff(g, &legal, true)?;
        crate::impls::kr_weaponry::boundary(g)?;
    }
    if copies > 0 && !countered {
        crate::human::human::copies_priority(g, p, name)?;
    }
    if countered {
        return Ok(false);
    }
    let legal = there(g);
    if legal.is_empty() && !targets.is_empty() {
        gone(g);
    } else {
        eff(g, &legal, false)?;
    }
    crate::impls::kr_weaponry::boundary(g)?;
    Ok(true)
}

/// `ability_run_at` for card code's ability with the one target permanent `m` (the AI's, chosen as its cost is paid);
/// `words`: the permanents it may target
pub fn ability_run_on(
    g: &mut Game,
    p: PlayerId,
    src: PermId,
    name: &str,
    m: PermId,
    words: impl Fn(&Game, PermId) -> bool + Send + Sync + 'static,
    mut eff: impl FnMut(&mut Game, PermId) -> Res,
) -> Res<bool> {
    let rule = AimRule { ok: std::sync::Arc::new(words), more: false, each: false, any: false, numbered: None };
    ability_run_at(g, p, Some(src), None, name, None, &[Target::Perm(m)], rule, |g, ts, _| {
        for &t in ts {
            if let Target::Perm(m) = t {
                eff(g, m)?;
            }
        }
        Ok(())
    })
}

/// may p's equip ability of e target creature m (CR 702.6a; shroud and protection stop p's own too)? Asked before an
/// equip is offered and before it is paid for: the ability window refuses such a target after the cost
pub fn may_equip(g: &Game, p: PlayerId, e: PermId, m: PermId) -> bool {
    crate::engine::values::may_target(g, p, colors_of(g, e), m)
}

/// pay equip {n} for equipment e onto m; it attaches if the ability resolves and both are still there
pub fn equip_to(g: &mut Game, p: PlayerId, e: PermId, m: PermId, n: u32) -> Res<bool> {
    if !may_equip(g, p, e, m) || !pay(g, p, n, "", false)?.ok() {
        return Ok(false);
    }
    crate::impls::cloud::note_equip(g, p); // Forge Anew: the first equip of the turn is spent
    if crate::impls::t6_copies::image_targeted(g, m)? && !g.perm(m).on_bf {
        return Ok(true); // --- card-models-2: a Phantasmal Image targeted by the equip
    }
    equip_ability(g, p, e, m)?;
    Ok(true)
}

/// --- model-gaps-a3: the equip ability of e aimed at m (its cost paid) on the stack and carried out. A copy of it
/// (Peter Parker's Camera, Rings of Brighthearth) attaches too, to a new target the person may choose; the AI keeps
/// the target (a copy is never worth a Camera to it). True if the ability resolved.
pub fn equip_ability(g: &mut Game, p: PlayerId, e: PermId, m: PermId) -> Res<bool> {
    let name = format!("equip to {}", g.perm(m).name);
    let at = std::cell::Cell::new(m);
    let aim = aim_cell(&at, rule::yours(p));
    ability_run_w(g, p, Some(e), None, &name, None, aim, 0.0, |g, is_copy| {
        let mut t = at.get();
        if is_copy && crate::human::is_human(g, p) {
            let cre: Vec<PermId> = g
                .player(p)
                .perms
                .iter()
                .copied()
                .filter(|&x| x != e && g.perm(x).on_bf && !g.perm(x).phased && g.is_creature(x))
                .collect();
            let labels: Vec<String> = cre.iter().map(|&x| g.perm(x).name.to_string()).collect();
            let prompt = format!("The copy of the equip ability: attach {} to which creature?", g.perm(e).name);
            if let Some(j) =
                crate::human::choices::choose(g, p, "target", &prompt, &labels, Some("keep the target"), None)?
            {
                t = cre[j];
            }
        }
        // (checked again as it resolves: "target creature you control", CR 608.2b; the Equipment stays where it was)
        if g.perm(t).on_bf && g.perm(e).on_bf && g.perm(t).owner == p && g.is_creature(t) {
            g.perm_mut(e).attached = Some(t);
            crate::engine::chars::ability_timestamp(g, e);
        }
        Ok(())
    })
}

/// Item goes on the stack and every player gets priority, p first then in turn order. A response goes on the stack
/// above it, gets its own round, and resolves when everyone passes on it; then the active player gets priority
/// again. True once everyone passes with the item on top (the caller resolves it), false if it was countered.
pub fn stack_window(g: &mut Game, p: PlayerId, item: StackItem) -> Res<bool> {
    Ok(window_aim(g, p, item)?.0)
}

/// `stack_window`, also giving the item's target as it leaves the stack
fn window_aim(g: &mut Game, p: PlayerId, item: StackItem) -> Res<(bool, Option<PermId>)> {
    let id = item.id;
    g.stack_pushes = g.stack_pushes.max(id);
    g.stack.push(item);
    let r = (|| {
        if !g.trig_queue.is_empty() && g.resolving == 0 {
            flush_triggers(g)?; // its cast triggers resolve first
        }
        priority(g, id, p)
    })();
    let countered = item_countered(g, id);
    let at = g.stack.iter().find(|x| x.id == id).and_then(|x| x.ctx.target);
    remove_item(g, id);
    r?;
    Ok((!countered, at))
}

/// --- kr-weaponry: an ability of `src` goes on the stack and its controller keeps priority (no round of it yet, so the
/// ability can be answered with more of its own before anyone else acts): Thran Weaponry's loop puts every activation
/// on the stack, untapping it in response to each one. The ability resolves when the caller settles it (`settle_held`),
/// top item first. Returns its id.
pub fn hold_ability(g: &mut Game, p: PlayerId, src: PermId, name: &str, imp: f64) -> u32 {
    let card = g.perm(src).cd;
    let full = format!("{}: {name}", src_name(g, Some(src)));
    let it =
        new_item(g, p, card, Ctx { source: Some(src), ..Ctx::default() }, "ability", imp, StackKind::Ability, full);
    let id = it.id;
    g.stack_pushes = g.stack_pushes.max(id);
    g.stack.push(it);
    id
}

/// --- kr-weaponry: everyone gets priority with the held ability `id` (on top of the stack) and it leaves the stack. True if
/// it was not countered (the caller carries out its effect), as `stack_window` says.
pub fn settle_held(g: &mut Game, p: PlayerId, id: u32) -> Res<bool> {
    let r = priority(g, id, p);
    let countered = item_countered(g, id);
    remove_item(g, id);
    r?;
    Ok(!countered)
}

/// --- kr-weaponry: a held ability that is still on the stack leaves it (a loop cut short by an error)
pub fn drop_held(g: &mut Game, id: u32) {
    remove_item(g, id);
}

fn item_countered(g: &Game, id: u32) -> bool {
    item(g, id).is_some_and(|it| it.countered)
}

fn priority(g: &mut Game, id: u32, first: PlayerId) -> Res {
    let (mut start, mut rounds) = (first, 0);
    while !g.over && on_stack(g, id) && !item_countered(g, id) {
        let order: Vec<PlayerId> =
            std::iter::once(start).chain(g.after(start)).filter(|&q| g.player(q).alive).collect();
        let (mut passes, mut k, mut acted) = (0, 0, false);
        while passes < order.len() && !g.over {
            let q = order[k % order.len()];
            if take_priority(g, q, id)? {
                acted = true; // a response resolved (or was countered) above the item
                break;
            }
            passes += 1;
            k += 1;
        }
        if !acted {
            return Ok(()); // everyone passed in succession: the item resolves
        }
        rounds += 1;
        if rounds > 12 {
            return Ok(()); // a runaway exchange of responses
        }
        start = g.active.filter(|&a| g.player(a).alive).unwrap_or(first);
    }
    Ok(())
}

/// q has priority with the item on top of the stack; true if q put something on the stack (it has resolved by now)
fn take_priority(g: &mut Game, q: PlayerId, _id: u32) -> Res<bool> {
    // (under split second a person still has priority, for special actions and mana abilities; the AI uses neither
    // then. Conqueror's Flail stops casting only: `ai_respond`, `use_allowed`)
    if !g.player(q).alive
        || g.over
        || (g.locks_used && !crate::human::is_human(g, q) && crate::engine::cast::split_second_up(g))
        || g.plan_for.is_some_and(|x| x != q)
    // --- ai-planner: a planner's copy: only its player acts
    {
        return Ok(false);
    }
    let n = g.stack_pushes;
    let prev = g.priority_of.replace(q);
    let r = crate::impls::noncombat_damage::outside(g, |g| {
        if crate::human::is_human(g, q) { crate::human::human::stack_priority(g, q) } else { ai_respond(g, q) }
    });
    g.priority_of = prev;
    r?;
    Ok(g.stack_pushes != n)
}

/// a spell cast by its own card code (not cast_card): it goes on the stack with a round of priority. True if it
/// resolves (the caller carries out its effect), false if it was countered.
pub fn counter_window(g: &mut Game, p: PlayerId, c: CardId, imp: f64, aff: Vec<(PlayerId, f64)>) -> Res<bool> {
    Ok(counter_window_by(g, p, c, imp, aff)?.0)
}

/// `counter_window`, also returning the card that countered the spell. A caller whose spell was countered puts the card where
/// the counter sends it with `cast::countered_to_zone` (the graveyard, or the library, the hand ...), not always the graveyard
pub fn counter_window_by(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    imp: f64,
    aff: Vec<(PlayerId, f64)>,
) -> Res<(bool, Option<CardId>)> {
    // (a spell that can't be countered gets its round of priority too: it may be targeted for a counterspell's other
    // effects, taken (Commandeer), exiled (Mindbreak Trap) or changed)
    let name = g.db.get(c).name.to_string();
    let mut it = new_item(g, p, Some(c), Ctx::default(), "hand", imp, StackKind::Spell, name);
    it.aff = aff;
    // remember who countered it (Python's LAST_COUNTER)
    let out = stack_window_item(g, p, it)?;
    if out.countered {
        g.last_counter = out.countered_by;
    } else if out.controller != p {
        // taken (Commandeer): its new controller carries out what the card's tags say, and the caller does nothing
        if g.player(out.controller).alive {
            // the draw mode the card's own code casts (`alela`); for every other card, what its tags say
            if &*g.db.get(c).name == "Fatehold Charm" {
                crate::impls::alela::fatehold_effect(g, out.controller)?;
            } else {
                let sym = crate::sym::intern("copy"); // (no card moves: the caller puts it where a spell that left goes)
                crate::engine::cast::resolve(g, out.controller, c, &out.ctx, sym)?;
            }
        }
        return Ok((false, None));
    }
    Ok((!out.countered, out.countered_by))
}

/// What a response changed of a spell while it waited: every field that names a target, and the card's owner (Commandeer),
/// taken from `now` (the item as it left the stack) into `ctx` where it differs from `sent` (the item as it went on). The
/// spell resolves with these.
pub fn carry_targets(ctx: &mut Ctx, sent: &Ctx, now: &Ctx) {
    macro_rules! carry {
        ($($f:ident),*) => {$(
            if now.$f != sent.$f {
                ctx.$f = now.$f.clone();
            }
        )*};
    }
    carry!(target, face, perms, faces, slots, cards, rean_target, rean_src, counter, also, owner);
}

// ------------------------------------------------------------------ a spell cast by its own card code
/// a card-coded spell on the stack, its cast triggers above it, ahead of its round of priority (`cast_finish`)
pub struct Pending {
    id: u32,
    /// the card that is cast, the spell itself unless it is a face of another (Harnfel, Tergrid's Lantern)
    phys: CardId,
    /// where it was cast from, as `cast::cast_card`'s zones: "hand", "gy" (flashback: exiled instead of reaching the
    /// graveyard), "mgy", "escape", "cmd", "copy" (no card)
    zone: Sym,
    sent: Ctx,
    /// the cast triggers queued before it: those after this go above it
    mark: usize,
}

impl Pending {
    /// its targets are those its tags and modes say, as a spell `cast_card` casts
    pub fn generic(self, g: &mut Game) -> Self {
        if let Some(it) = g.stack.iter_mut().find(|x| x.id == self.id) {
            it.generic = true;
        }
        self
    }

    /// its stack item
    pub fn id(&self) -> u32 {
        self.id
    }

    /// the spell is a face of the card `phys`: that card goes where a counter sends it
    pub fn of(mut self, phys: CardId) -> Self {
        self.phys = phys;
        self
    }
}

/// p's card c, cast by its own card code (not `cast_card`) from `zone` and already paid for and taken out of that zone:
/// it goes on the stack with `ctx` (its targets, so that a response can see and change them), then its cast triggers above
/// it (CR 601.2a, 601.2i)
pub fn cast_begin(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    zone: Sym,
    ctx: Ctx,
    imp: f64,
    aff: Vec<(PlayerId, f64)>,
) -> Res<Pending> {
    // the mana spent on it (CR 601.2h): the record of the payment just made goes with the spell, for its cast triggers
    // (`cast::spent_record`) and for the permanent it enters as
    let mut ctx = ctx;
    if ctx.mana_spent == 0 {
        (ctx.mana_spent, ctx.mana_colored) = crate::engine::cast::take_mana_record(g, p);
    }
    (g.entering_spent, g.entering_colored) = (ctx.mana_spent, ctx.mana_colored);
    let spell = cast_push(g, p, c, zone, ctx.clone(), imp, aff);
    // cast triggers see its targets and X; a caller that already says what they are is left alone
    let mine = g.cur_cast.as_ref().is_none_or(|x| x.0 != c);
    let outer = mine.then(|| g.cur_cast.replace((c, ctx.clone(), zone)));
    let r = on_cast(g, p, c)
        .and_then(|()| crate::impls::card_models3::spell_targeted(g, &ctx))
        .and_then(|()| flush_since(g, spell.mark));
    if let Some(outer) = outer {
        g.cur_cast = outer;
    }
    if let Err(e) = r {
        remove_item(g, spell.id);
        return Err(e);
    }
    Ok(spell)
}

/// `cast_begin` without the cast triggers: a caller that carries them out itself (a cast copy) does so between this and
/// `cast_finish`, with `flush_above`
pub fn cast_push(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    zone: Sym,
    ctx: Ctx,
    imp: f64,
    aff: Vec<(PlayerId, f64)>,
) -> Pending {
    let name = g.db.get(c).name.to_string();
    let mut it = new_item(g, p, Some(c), ctx.clone(), zone, imp, StackKind::Spell, name);
    it.aff = aff;
    let mark = g.trig_queue.len();
    Pending { id: push_item(g, it), phys: c, zone, sent: ctx, mark }
}

/// the triggers queued since `spell` went on the stack go above it (CR 601.2i), also while something else resolves
pub fn flush_above(g: &mut Game, spell: &Pending) -> Res {
    flush_since(g, spell.mark)
}

/// The round of priority of a card-coded spell, and what became of it. A permanent that counters a spell as it is cast
/// (`cast::countered_as_cast`) is asked here, once, when the cast triggers have happened. Some: it resolves; the player is who controls it
/// now (the caster, or whoever took it: the caller carries out what it says for them), the `Ctx` is what it has now (a
/// target a response changed), and the caller puts the card away. None: it doesn't, and the card has already been put
/// where that sends it (`cast::countered_to_zone`); the caller does nothing more with it
pub fn cast_finish(g: &mut Game, p: PlayerId, spell: Pending) -> Res<Option<(PlayerId, Ctx)>> {
    let Pending { id, phys, zone, sent, .. } = spell;
    let Some(mut it) = item(g, id).cloned() else { return Ok(None) };
    let gone = g.over || !g.player(p).alive;
    if !gone && !it.countered {
        it.countered = it.card.is_some_and(|c| crate::engine::cast::countered_as_cast(g, p, c, &it.ctx));
    }
    let out = if gone || it.countered {
        remove_item(g, id);
        it
    } else {
        window_pushed(g, p, id, false)?
    };
    if out.countered {
        g.last_counter = out.countered_by;
        crate::engine::cast::countered_to_zone(g, p, phys, zone, &out.ctx, out.countered_by)?;
        return Ok(None);
    }
    if g.over || !g.player(p).alive {
        crate::engine::cast::countered_to_zone(g, p, phys, zone, &out.ctx, None)?;
        return Ok(None);
    }
    if !g.player(out.controller).alive {
        // whoever took it left the game: the spell is exiled (CR 800.4a)
        if zone != "copy" {
            let owner = out.ctx.owner.unwrap_or(p);
            g.player_mut(owner).exile.push(phys);
        }
        return Ok(None);
    }
    let mut ctx = sent.clone();
    carry_targets(&mut ctx, &sent, &out.ctx);
    // (a creature cast and entering in response left its own record: this spell's is the one it enters with)
    (g.entering_spent, g.entering_colored) = (ctx.mana_spent, ctx.mana_colored);
    Ok(Some((out.controller, ctx)))
}

/// `cast_begin` and `cast_finish`
pub fn cast_window(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    zone: Sym,
    ctx: Ctx,
    imp: f64,
    aff: Vec<(PlayerId, f64)>,
) -> Res<Option<(PlayerId, Ctx)>> {
    let spell = cast_begin(g, p, c, zone, ctx, imp, aff)?;
    cast_finish(g, p, spell)
}

/// The spells cast by their own card code whose target their tags don't name: what `p`, their controller now, may target
/// with card c, and whether it helps what it targets. None: any other spell. (Twinflame has any number: `own_target`)
pub fn coded_targets(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Option<(Vec<Target>, bool)> {
    use crate::cards::Types;
    if ctx.counter.is_some() || (ctx.target.is_none() && ctx.face.is_none() && ctx.perms.is_empty()) {
        return None;
    }
    let d = g.db.get(c);
    let name = d.name.split(" // ").next().unwrap_or_default();
    let mine = |m: PermId| g.player(p).perms.contains(&m);
    let creature = |m: PermId| g.is_creature(m);
    let alive = || g.players.iter().filter(|q| q.alive).map(|q| q.id);
    let perms = |ok: &dyn Fn(PermId) -> bool| {
        g.players
            .iter()
            .flat_map(|q| q.perms.iter().copied())
            .filter(|&m| ok(m) && crate::engine::values::may_target(g, p, d.colors, m))
            .map(Target::Perm)
            .collect::<Vec<_>>()
    };
    Some(match name {
        "Bloodsoaked Insight" => (g.opps(p).map(Target::Player).collect(), false),
        "Brazen Borrower" => (perms(&|m| !mine(m)), false),
        "Primal Might" => (perms(&creature), true),
        "Gods Willing" | "Valorous Stance" | "Slip Out the Back" => (perms(&creature), true),
        "Boros Charm" => (alive().map(Target::Player).collect(), false),
        "Ephemerate" | "Momentary Blink" | "Royal Treatment" | "Blossoming Defense" | "Electroduplicate" => {
            (perms(&|m| mine(m) && creature(m)), true)
        }
        "Molten Duplication" => {
            let artifact = |m: PermId| crate::engine::values::ptypes(g, m).has(Types::ARTIFACT);
            (perms(&|m| mine(m) && (creature(m) || artifact(m))), true)
        }
        "Dark Endurance" | "Benevolent Blessing" | "Legolas's Quick Reflexes" | "Heat Shimmer" => {
            (perms(&creature), true)
        }
        "Karametra's Blessing"
        | "Stoneskin"
        | "Sentinel's Eyes"
        | "Indebted Spirit"
        | "Eidolon of Countless Battles" => (perms(&creature), true),
        "Shardmage's Rescue" | "Twinflame" | "Heroic Sacrifice" => (perms(&|m| mine(m) && creature(m)), true),
        "Clever Concealment" => (perms(&mine), true),
        "Apostle's Blessing" => {
            let artifact = |m: PermId| crate::engine::values::ptypes(g, m).has(Types::ARTIFACT);
            (perms(&|m| mine(m) && (creature(m) || artifact(m))), true)
        }
        "Blacksmith's Skill" => {
            let mut any = perms(&|_| true);
            any.extend(g.players.iter().flat_map(|q| q.lands.iter().copied()).map(Target::Perm));
            (any, true)
        }
        "Dizzy Spell" | "Icy Reception" | "Razorgrass Ambush" => (perms(&creature), false),
        "Spite" => (perms(&|m| creature(m) && !crate::engine::values::colors_of(g, m).has('B')), false),
        "Ray of Command" => (perms(&|m| creature(m) && !mine(m)), false),
        "Kaervek's Purge" => {
            let x = |m: PermId| crate::engine::values::mv_of(g, m) as i32;
            (perms(&|m| creature(m) && x(m) == ctx.x), false)
        }
        _ => return None,
    })
}

/// the permanent a card-coded spell is aimed at as it resolves for `who`: the one on its stack item, while that is a
/// legal target for them (a taken spell's old one may not be; its caster's own was checked as it was cast)
pub fn still_aimed(g: &Game, who: PlayerId, caster: PlayerId, c: CardId, ctx: &Ctx) -> Option<PermId> {
    let t = ctx.target?;
    (who == caster || coded_targets(g, who, c, ctx).is_none_or(|x| x.0.contains(&Target::Perm(t)))).then_some(t)
}

/// One creature of a taken "any number of target creatures you control" spell (Twinflame): `who`, its new controller,
/// may choose a new one among their own (a person is asked, and may choose none; the AI takes its most valuable)
pub fn own_target(g: &Game, who: PlayerId, taken: &[PermId], spell: CardId) -> Res<Option<PermId>> {
    let cands: Vec<PermId> = g
        .player(who)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && !g.perm(m).phased && !taken.contains(&m))
        .collect();
    if cands.is_empty() {
        return Ok(None);
    }
    if crate::human::is_human(g, who) {
        let labels: Vec<String> = cands.iter().map(|&m| g.perm(m).name.to_string()).collect();
        let prompt = format!("{}: choose a new target", g.db.get(spell).name);
        let k = crate::human::choices::choose(g, who, "target", &prompt, &labels, Some("none"), None)?;
        return Ok(k.map(|k| cands[k]));
    }
    Ok(cands.into_iter().max_by(|&a, &b| pval(g, a).total_cmp(&pval(g, b))))
}

/// stack_window, also returning the card that countered the item
pub fn stack_window_keep(g: &mut Game, p: PlayerId, new: StackItem) -> Res<(bool, Option<CardId>)> {
    let it = stack_window_item(g, p, new)?;
    Ok((!it.countered, it.countered_by))
}

/// stack_window, returning the item as it left the stack: its controller and ctx may have changed (a stolen spell,
/// a new target), and `cast_card` resolves the spell with them
pub fn stack_window_item(g: &mut Game, p: PlayerId, new: StackItem) -> Res<StackItem> {
    window_item(g, p, new, false)
}

/// `stack_window_item`; with `rings`, the person's Rings of Brighthearth get their trigger between the push and the
/// round of priority (an activated ability of theirs: `ability_window_ex`, `ability_window_card_rc`)
fn window_item(g: &mut Game, p: PlayerId, new: StackItem, rings: bool) -> Res<StackItem> {
    let id = push_item(g, new);
    window_pushed(g, p, id, rings)
}

/// the round of priority of the item `id` is for the people at the table: no AI would answer it with nobody there, so
/// none answers it with a person there (an AI's play never depends on who else is seated). It still answers what a person
/// does above it
pub fn only_people(g: &mut Game, id: u32) {
    let ais: Vec<PlayerId> = g.players.iter().map(|q| q.id).filter(|&q| !crate::human::is_human(g, q)).collect();
    if let Some(it) = g.stack.iter_mut().find(|x| x.id == id) {
        it.passed.extend(ais);
    }
}

/// put an item on the stack, ahead of its round of priority (`window_pushed`): its id
pub fn push_item(g: &mut Game, new: StackItem) -> u32 {
    let id = new.id;
    g.stack_pushes = g.stack_pushes.max(id);
    g.stack.push(new);
    id
}

/// the round of priority of the item `id`, already on the stack (a spell whose cast triggers went on above it): the
/// item as it leaves the stack, as `stack_window_item` returns it
pub fn window_pushed(g: &mut Game, p: PlayerId, id: u32, rings: bool) -> Res<StackItem> {
    let r = (|| {
        if !g.trig_queue.is_empty() && g.resolving == 0 {
            flush_triggers(g)?;
        }
        if rings {
            rings_offer(g, p, id)?;
        }
        priority(g, id, p)
    })();
    let it = item(g, id).cloned();
    remove_item(g, id);
    r?;
    Ok(it.expect("the item is still on the stack until stack_window takes it off"))
}

pub fn mistrised(g: &Game, c: CardId) -> bool {
    g.unc_cast == Some((c, g.turn_stamp()))
}

/// can the spell on the stack be countered: not an uncounterable card, not made uncounterable (Allosaurus Shepherd,
/// Cavern of Souls) and not under Veil of Summer this turn
pub fn counterable(g: &Game, it: &StackItem) -> bool {
    let veiled = it.kind == StackKind::Spell && crate::engine::values::veil_shield(g, it.controller);
    counterable_but_veil(g, it) && !veiled
}

/// the stack item of the spell `c` a copier aims at (the topmost of that card not countered)
pub fn spell_item_of(g: &Game, c: CardId) -> Option<u32> {
    g.stack.iter().rev().find(|x| x.kind == StackKind::Spell && x.card == Some(c) && !x.countered).map(|x| x.id)
}

/// is the spell a copier aimed at still there to be copied (None: it never was an item of its own)
pub fn still_copyable(g: &Game, item: Option<u32>) -> bool {
    item.is_none_or(|id| g.stack.iter().any(|x| x.id == id && !x.countered))
}

/// `counterable` without Veil of Summer: Mindbreak Trap exiles a spell, it does not counter it (Veil does not stop it)
pub fn counterable_but_veil(g: &Game, it: &StackItem) -> bool {
    let Some(c) = it.card else { return true };
    !(g.db.get(c).tag(Tag::Unc) || crate::engine::hooks::any_uncounterable(g, it.controller, c) || mistrised(g, c))
}

/// does card c take a spell off the stack without countering it (Mindbreak Trap's exile, a return or a remand:
/// `cast::returns_to_hand`), so that a spell that can't be countered is still a legal target for it
pub fn moves_spell(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    &*d.name == "Mindbreak Trap" || crate::engine::cast::returns_to_hand(d)
}

/// can Mindbreak Trap take this item: any spell on the stack. It exiles, it does not counter, so a spell that can't be
/// countered (an uncounterable card, Allosaurus Shepherd, Cavern of Souls, Veil of Summer) is still a legal target
pub fn trap_exilable(_g: &Game, it: &StackItem) -> bool {
    it.kind == StackKind::Spell && it.card.is_some()
}

/// The AI with priority: counter the spell on top of the stack (or a counterspell aimed at its own spell), or pass.
/// Python's `ai_respond`.
pub fn ai_respond(g: &mut Game, q: PlayerId) -> Res {
    let Some(top) = g.stack.last() else { return Ok(()) };
    if top.controller == q
        && top.kind == StackKind::Trigger
        && (top.imp >= 6.0 || crate::impls::t12_brago_meren::resonator_wants(g, q, top))
        && top.ctx.trigger.is_some()
        && !top.passed.contains(&q)
    {
        // q's own important trigger: copy it (Peter Parker's Camera; --- Tiers 1/2 (brago-meren): Strionic Resonator)
        let top_id = top.id;
        g.stack.last_mut().unwrap().passed.push(q);
        crate::cardcode::copy_ability(g, q, top_id)?;
        return Ok(());
    }
    if top.controller == q
        && top.kind == StackKind::Ability
        && !top.passed.contains(&q)
        && camera_ready(g, q)
        && (top.ctx.dsl_ab.is_some_and(|(cd, idx)| crate::dsl::ability_worth(g, q, cd, idx) >= CAMERA_WORTH)
            || top.ctx.copy_worth.is_some_and(|w| w >= CAMERA_WORTH))
    {
        // --- card-models-2: q's own valuable activated ability (a tutor ...): the Camera copies it
        let top_id = top.id;
        g.stack.last_mut().unwrap().passed.push(q);
        crate::impls::t6_copies::camera_copy(g, q, top_id)?;
        return Ok(());
    }
    if top.controller == q || top.passed.contains(&q) {
        return Ok(());
    }
    let top_id = top.id;
    g.stack.last_mut().unwrap().passed.push(q);
    let top = g.stack.last().unwrap().clone();
    // Siren Stormtamer: a spell or ability aimed at q or q's creature
    if !top.countered && crate::impls::t6_counters::stormtamer_respond(g, q, top_id)? {
        return Ok(());
    }
    if top.kind != StackKind::Spell {
        // an ability (or trigger): Azorius Guildmage, Tishana's Tidebinder
        // --- card-models-2: an ability aimed at q's permanent: Redirect Lightning turns it on its controller's own
        if top.ctx.target.is_some_and(|t| g.perm(t).owner == q)
            && crate::impls::t6_redirects::redirect_ability(g, q, top_id)?
        {
            return Ok(());
        }
        // (a channel ability aimed at q's permanent is weighed as a removal spell aimed at it: q's own threshold)
        if top.imp >= 6.0 || (!top.aff.is_empty() && value_seen_by(g, q, &top) >= ai_counter_threshold(g, q)) {
            crate::cardcode::answer_ability(g, q, top_id)?;
        }
        return Ok(());
    }
    // Kozilek, the Great Distortion on the battlefield: discard a card with the spell's mana value to counter it
    if crate::impls::eldrazi_core::distortion_respond(g, q, top_id)? {
        return Ok(());
    }
    if crate::engine::values::silenced(g, q) {
        return Ok(()); // Conqueror's Flail: what is left is casting
    }
    // --- cloud-gaps: Judgment of Alexander in response to a big burn spell aimed at q
    if top.ctx.face == Some(q) && crate::impls::cloud::judgment_respond(g, q, &top)? {
        return Ok(());
    }
    let hand = g.player(q).hand.clone();
    if top.generic
        && hand.iter().any(|&x| crate::impls::t6_counters::STACK_RESPONSES.contains(&&*g.db.get(x).name))
        && crate::impls::t6_counters::stack_response(g, q, top_id)?
    {
        return Ok(()); // Misdirection, Commandeer, Sudden Substitution
    }
    // a counterspell aimed at q's spell: Veil of Summer, in response (any counter: the spell can't be countered)
    if top.ctx.counter.or(top.ctx.aim).is_some() && crate::cardcode::veil_respond(g, q, top_id)? {
        return Ok(());
    }
    // a counterspell aimed at q's important spell: Misdirection changes its target
    if top.ctx.counter.is_some() && crate::impls::t6_counters::misdirect_counter(g, q, top_id)? {
        return Ok(());
    }
    // --- card-models-2: a counterspell aimed at q's important spell: Redirect Lightning turns it on another spell
    if top.ctx.counter.is_some() && crate::impls::t6_redirects::redirect_counter(g, q, top_id)? {
        return Ok(());
    }
    // nothing to respond with: no counter on top, none in hand, in the graveyard (gycast) or through a Bösium Strip
    if counter_on_top(g, q).is_none()
        && !hand.iter().any(|&x| g.db.get(x).tag(Tag::Ctr) || &*g.db.get(x).name == RETURNS_ON_ENTER)
        && gycast::gy_counters(g, q).is_empty() // --- gycast P2c: a counterspell the graveyard lets q cast
        && gy_casters::strip_counter(g, q).is_none()
    // ... or one a Bösium Strip would
    {
        return Ok(());
    }
    // a spell that can't be countered (Veil of Summer, Cavern of Souls, Shepherd, an uncounterable card): only
    // Mindbreak Trap answers it (it exiles; it does not counter)
    let veiled = !counterable(g, &top) && trap_exilable(g, &top) && top.ctx.counter.is_none();
    if !counterable(g, &top) && !veiled {
        return Ok(());
    }
    let c = top.card.unwrap();
    if let Some(target) = top.ctx.counter.or(top.ctx.aim) {
        // a counterspell: answer it only to save your own spell
        let Some(t) = item(g, target) else { return Ok(()) };
        if t.controller != q || t.imp < 6.0 {
            return Ok(());
        }
        if &*g.db.get(c).name == "Flusterstorm" {
            // countering one of them only helps when it brings the {1}s within reach
            let n = 1 + aimed_copies(g, c, target, top_id);
            if can_pay(g, q, n, "", false) || !can_pay(g, q, n - 1, "", false) {
                return Ok(());
            }
        }
        answer_with_counter(g, q, c, None, top_id)?;
        return Ok(());
    }
    let imp = imp_seen_by(g, q, &top);
    let val = value_seen_by(g, q, &top);
    if val <= 0.0 && top.aff.is_empty() {
        return Ok(());
    }
    let answers = |x: CardId| g.db.get(x).tag(Tag::Ctr) || &*g.db.get(x).name == RETURNS_ON_ENTER;
    let nc = hand.iter().filter(|&&x| answers(x)).count()
        + usize::from(counter_on_top(g, q).is_some())
        + gycast::gy_counters(g, q).len()
        + usize::from(gy_casters::strip_counter(g, q).is_some());
    let mut thr = ai_counter_threshold(g, q);
    if nc == 0 {
        return Ok(());
    }
    // (a veiled spell: only what moves it off the stack without countering it can answer it)
    let only: Option<String> = if veiled {
        item(g, top_id)
            .and_then(|it| pick_counter_where(g, q, c, Some(it), None, |x| moves_spell(g, x)))
            .map(|x| g.db.get(x).name.to_string())
    } else {
        None
    };
    let only = only.as_deref();
    if veiled && only.is_none() {
        return Ok(());
    }
    let pk = item(g, top_id).and_then(|it| pick_useful(g, q, it, only));
    if pk.is_none() && pick_counter_only(g, q, c, only).is_some() {
        return Ok(()); // what q holds can't do anything to it
    }
    if let Some(pk) = pk {
        // Force of Will pitched (no mana for it): two cards for one
        let cost = counter_cost(g, pk, Some(c), q);
        if g.db.get(pk).tag(Tag::Free) && !crate::engine::mana::can_pay_price(g, q, pk, &cost, false) {
            thr += 1.5;
        } else if altcost::use_alt(g, q, pk, Some(c), &cost) {
            thr += 1.5 * altcost::lost(g, q, pk, Some(c)); // cards given up for the alternative cost
        }
    }
    // Tier 6: the table rules decide (archenemy, win steps), not the look-ahead
    if crate::impls::t6_plans::is_t6(g, q) {
        use ai::t6_table::Verdict;
        match ai::t6_table::counter_verdict(g, q, &top, val, thr, nc) {
            Verdict::Counter => {}
            Verdict::Pass => return Ok(()),
            Verdict::Roll(v, t) => {
                if g.rng.random() > ai::wants_counter(v, t, nc) {
                    return Ok(());
                }
            }
        }
    } else {
        // --- engine-followups (2026-11-06): with an opponent near a combo (`brain::near_combo_table`), the last two
        // counters wait for the combo: no counter for a spell that is no combo piece, no tutor and not important
        // (Mana Drain on a Goblin Ringleader, Mystic Confluence on an Esper Sentinel while Urza assembled his combo)
        let d = g.db.get(c);
        let wanted = crate::cardcode::is_combo_piece(g, c) || d.tag(Tag::Tut) || d.tag(Tag::Seal) || imp >= 7.0;
        let near = crate::ai::brain::near_combo_table(g, q) || crate::ai::brain::combo_commander_out(g, q);
        if !veiled && nc <= 2 && !wanted && near {
            return Ok(());
        }
        // the look-ahead decides counters to the active player's spell in their main phase (not one under Veil of
        // Summer: its copies play out an ordinary counterspell)
        match if veiled { None } else { ai::search_counter(g, q, top.controller, c, top.generic) } {
            Some(false) => return Ok(()),
            Some(true) => {}
            None => {
                if g.rng.random() > ai::wants_counter(val, thr, nc) {
                    return Ok(());
                }
            }
        }
    }
    if !veiled && imp >= 6.0 && crate::cardcode::hullbreaker_counter(g, q, c)? {
        g.bounced_spell = true;
        if let Some(it) = g.stack.iter_mut().find(|it| it.id == top_id) {
            it.countered = true;
        }
        return Ok(());
    }
    answer_with_counter(g, q, c, only, top_id)
}

/// the importance a spell needs before q counters it: the table's setting for q's deck, else the default lowered for decks built
/// around counterspells
pub fn ai_counter_threshold(g: &Game, q: PlayerId) -> f64 {
    match g.settings.counter_threshold(g.player(q).key) {
        Some(t) => t as f64,
        None => ai::counter_threshold(g, q, g.settings.cthresh_default as f64),
    }
}

/// q has decided to counter the spell c on the stack (item `top_id`): the counterspell it would cast now, from its hand, the
/// top of its library or its graveyard. --- gycast P2c: with none, a Bösium Strip that turns the counterspell on top of its
/// graveyard into a castable card ({3} and the tap, at instant speed) is activated first, when the mana pays for both and the
/// counterspell would then be cast
fn answer_with_counter(g: &mut Game, q: PlayerId, c: CardId, only: Option<&str>, top_id: u32) -> Res {
    let pick = |g: &Game, only: Option<&str>| item(g, top_id).and_then(|it| pick_useful(g, q, it, only));
    if let Some(ctr) = pick(g, only) {
        cast_counter_spell(g, q, ctr, top_id)?;
        return Ok(());
    }
    let Some((m, ctr)) = gy_casters::strip_counter(g, q).filter(|_| only.is_none()) else { return Ok(()) };
    let name = g.db.get(ctr).name.to_string();
    // (weighed as if the Strip had been activated: the counterspell is the card it would be cast from the graveyard, priced and
    // allowed its alternative costs as it then is). The Strip's {3} is paid first, so what is left must pay the counterspell:
    // its mana cost, or an alternative cost with the cost increases it still pays (Defense Grid)
    let pays = gycast::with_now(g, q, ctr, None, |g| {
        let cost = counter_cost(g, ctr, Some(c), q);
        can_pay(g, q, cost.generic() + 3, cost.pips(), false)
            || (counter_alt_label(g, q, ctr, Some(c)).is_some()
                && can_pay(g, q, 3 + altcost::tax(g, q, ctr), "", false))
    });
    if pays && gycast::with_now(g, q, ctr, None, |g| pick(g, Some(&name))) == Some(ctr) {
        // the Strip's {3} is paid with the counterspell's own mana still to come
        let cost = gycast::with_now(g, q, ctr, None, |g| counter_cost(g, ctr, Some(c), q));
        let activated =
            crate::engine::reserve::keeping(g, q, vec![crate::engine::reserve::Later::spell(ctr, &cost)], |g| {
                gy_casters::strip_activate(g, m, q)
            });
        if activated? && let Some(ctr) = pick(g, None) {
            cast_counter_spell(g, q, ctr, top_id)?;
        }
    }
    Ok(())
}

/// The importance of `it` as responder q reads it: its own `imp`, which is read from public information and is the same
/// for every tier (JD, 2026-12-23: opponents of every tier answer Ad Nauseam as any other winning spell), except for a
/// spell that could take out other players and not q (q can't lose, or is out of its reach): that is still high when it
/// would leave its controller the likely winner, else what the spell is worth apart from any win.
pub fn imp_seen_by(g: &Game, q: PlayerId, it: &StackItem) -> f64 {
    if it.kind == StackKind::Spell
        && it.controller != q
        && it.card.is_some_and(|c| crate::impls::combos::last_chance_part(g, q, it.controller, c))
    {
        return it.imp.max(cast::WIN_IMP);
    }
    let t = threats(g, it);
    if t.iter().all(|x| x.1.contains(&q)) {
        return it.imp;
    }
    let Some(c) = it.card else { return it.imp };
    let ordinary = cast::ordinary_imp(g, it.controller, c, &it.ctx);
    let own = threat_to(g, q, it.controller, &t);
    if own > 0.0 { own.max(ordinary) } else { ordinary.min(it.imp) }
}

/// how close the spell `it` comes to taking q out, or to winning the game past q, as the board stands now
/// (`cast::LIKELY_IMP` or more: stop it); 0 when it does neither
pub fn danger_to(g: &Game, q: PlayerId, it: &StackItem) -> f64 {
    threat_to(g, q, it.controller, &threats(g, it))
}

/// the ways the spell `it` could win or kill: (importance, the opponents it would take out)
fn threats(g: &Game, it: &StackItem) -> Vec<(f64, Vec<PlayerId>)> {
    let Some(c) = it.card.filter(|_| it.kind == StackKind::Spell) else { return vec![] };
    let p = it.controller;
    let mut v = vec![];
    let single = crate::ai::pool::win_threat(g, p, c, &it.ctx);
    if single.0 > 0.0 {
        v.push(single);
    }
    if cast::rated_by_lines(g, p, c, &it.ctx) {
        v.extend(crate::impls::combos::combo_threats(g, p, c, Some(it.ctx.x)));
    }
    v
}

/// what q reads in `threats` of p's: its own death; or, when others go and nobody but q would be left against p, a very
/// likely win of p's
fn threat_to(g: &Game, q: PlayerId, p: PlayerId, threats: &[(f64, Vec<PlayerId>)]) -> f64 {
    threats
        .iter()
        .map(|(v, reach)| {
            if reach.contains(&q) {
                *v
            } else if g.opps(p).all(|o| o == q || !g.player(o).alive || reach.contains(&o)) {
                v.min(cast::LIKELY_IMP)
            } else {
                0.0
            }
        })
        .fold(0.0, f64::max)
}

/// `StackItem::value_to(q)` with q's reading of the importance (`imp_seen_by`)
pub fn value_seen_by(g: &Game, q: PlayerId, it: &StackItem) -> f64 {
    it.aff.iter().find(|x| x.0 == q).map_or_else(|| imp_seen_by(g, q, it), |x| x.1)
}

// ------------------------------------------------------------------ counterspells
/// the mana value of spell c on the stack with X = x (CR 202.3e: every {X} counts)
pub fn spell_mv(g: &Game, c: CardId, x: i32) -> u32 {
    let d = g.db.get(c);
    d.cmc + d.xcount * x.max(0) as u32
}

/// the topmost spell on the stack with card c. Two items may share a card (a copy, two players' decks): code that has
/// chosen a spell asks about that item (`pick_counter_at`, `legal::check_counter_at`), not about its card
pub fn topmost(g: &Game, c: CardId) -> Option<&StackItem> {
    g.stack.iter().rev().find(|x| x.kind == StackKind::Spell && x.card == Some(c))
}

/// card c's spell on the stack: the one a counterspell is being aimed at (`Game::aimed`), else the topmost
fn spell_of(g: &Game, c: CardId) -> Option<&StackItem> {
    let is_c = |x: &&StackItem| x.kind == StackKind::Spell && x.card == Some(c);
    g.aimed.and_then(|id| g.stack.iter().find(|x| x.id == id).filter(is_c)).or_else(|| topmost(g, c))
}

/// run `f` with the counterspell's chosen target, and X, known to the price and the legality checks
pub fn aimed_at<T>(g: &mut Game, id: u32, x: Option<i32>, f: impl FnOnce(&mut Game) -> T) -> T {
    let prev = (g.aimed.replace(id), std::mem::replace(&mut g.aim_x, x));
    let r = f(g);
    (g.aimed, g.aim_x) = prev;
    r
}

/// the mana value of card c's spell on the stack (X = 0 when it is not there)
pub fn stack_mv(g: &Game, c: CardId) -> u32 {
    spell_of(g, c).map_or_else(|| spell_mv(g, c, 0), |x| crate::engine::cast::stack_mv(g, c, &x.ctx))
}

/// can counterspell ctr counter spell c, by its printed restriction (the `ctr` tag)? The spell is read from the stack
/// (its topmost item of that card: X, what it targets, who controls it). Whose counterspell it is: whoever holds it.
pub fn counter_ok(g: &Game, ctr: CardId, c: CardId) -> bool {
    let holder = |in_zone: &dyn Fn(&crate::state::Player) -> bool| g.players.iter().find(|p| in_zone(p)).map(|p| p.id);
    let q = holder(&|p| p.hand.contains(&ctr)).or_else(|| holder(&|p| p.gy.contains(&ctr))).unwrap_or(PlayerId(0));
    counter_ok_by(g, q, ctr, c)
}

/// `counter_ok` for q's counterspell
pub fn counter_ok_by(g: &Game, q: PlayerId, ctr: CardId, c: CardId) -> bool {
    counter_restriction(g, q, ctr, c, spell_of(g, c))
}

/// `counter_ok_by` for one spell on the stack
pub fn counter_ok_item(g: &Game, q: PlayerId, ctr: CardId, it: &StackItem) -> bool {
    it.kind == StackKind::Spell && it.card.is_some_and(|c| counter_restriction(g, q, ctr, c, Some(it)))
}

/// may q's counterspell ctr target this spell, as to whose it is, what it targets and its mana value against q's board
/// (CR 115.1)? The kind of spell is the rest of `counter_restriction`
pub fn counter_aim_ok(g: &Game, q: PlayerId, ctr: CardId, it: &StackItem) -> bool {
    it.card.is_none_or(|c| counter_aim_fits(g, q, ctr, c, Some(it)))
}

/// `counter_aim_ok` for the topmost spell with card c; true when no such spell is there
pub fn counter_aim_card(g: &Game, q: PlayerId, ctr: CardId, c: CardId) -> bool {
    topmost(g, c).is_none_or(|it| counter_aim_ok(g, q, ctr, it))
}

fn counter_aim_fits(g: &Game, q: PlayerId, ctr: CardId, c: CardId, it: Option<&StackItem>) -> bool {
    match g.db.get(ctr).tags.str(Tag::Ctr) {
        // Rebuff the Wicked: a spell that targets a permanent q controls
        Some("yours") => it.is_some_and(|x| {
            x.ctx.target.iter().chain(x.ctx.perms.iter()).any(|&m| g.perm(m).on_bf && g.perm(m).owner == q)
        }),
        // Spellstutter Sprite: mana value X or less, X = the Faeries q controls; before it is on the battlefield it is
        // one more as it enters
        Some("faeries") => {
            let here = g.player(q).perms.iter().any(|&m| g.perm(m).cd == Some(ctr));
            let entering = g.player(q).hand.contains(&ctr) || !here;
            it.map_or_else(|| spell_mv(g, c, 0), |x| crate::engine::cast::stack_mv(g, c, &x.ctx))
                <= faeries(g, q) + u32::from(entering)
        }
        // Hope-Ender Coatl, Sink into Stupor: a spell an opponent controls
        Some("opp") => it.is_none_or(|x| x.controller != q),
        _ => true,
    }
}

/// the kind of spell ctr's text names, and whose it is and what it targets (`counter_aim_fits`). The card on the stack is the
/// face that was cast (`impls::faces`): an adventure or a half of a split card is what is countered (CR 709.3a, 715.4)
fn counter_restriction(g: &Game, q: PlayerId, ctr: CardId, c: CardId, it: Option<&StackItem>) -> bool {
    let c = it.map_or(c, |x| crate::impls::faces::cast_as(g, c, &x.ctx));
    let d = g.db.get(c);
    let mv = it.map_or_else(|| spell_mv(g, c, 0), |x| crate::engine::cast::stack_mv(g, c, &x.ctx));
    if &*g.db.get(ctr).name == RETURNS_ON_ENTER {
        return true; // "return target spell or permanent": any spell (a creature card, so no `ctr` tag)
    }
    counter_aim_fits(g, q, ctr, c, it)
        && match g.db.get(ctr).tags.str(Tag::Ctr) {
            Some("any" | "yours" | "faeries" | "opp") => true,
            Some("nc") => !d.creature,
            Some("inst") => d.instant,                    // Dispel
            Some("is" | "ise") => d.instant || d.sorcery, // Flusterstorm, Muddle the Mixture
            Some("sor") => d.sorcery,                     // Warping Wail
            // Swan Song: "enchantment, instant, or sorcery" (an enchantment creature is an enchantment)
            Some("eis") => d.instant || d.sorcery || d.types.has(crate::cards::Types::ENCHANTMENT),
            Some("wb") => d.colors.has('W') || d.colors.has('B'), // Precise Redaction
            Some("mv4") => mv >= 4,
            Some("cre") => d.creature,
            Some("mv1") => mv == 1,                                   // Mental Misstep
            Some("cre2") => d.creature && (d.pow <= 2 || d.tgh <= 2), // Stern Scolding
            Some("blue") => d.colors.has('U'),                        // Pyroblast / Red Elemental Blast
            Some("crleg") => d.creature || d.tag(Tag::Leg),           // Icy Reception: creature or legendary spell
            // Disrupting Shoal counters a spell only if its mana value is X. The AI always chooses X equal to the spell's
            // mana value (`counter_cost`; the pitch needs a blue card of that value, `t6_counters::shoal_pitch`).
            Some("mvx") => true,
            _ => false,
        }
}

/// the Faeries q controls
pub fn faeries(g: &Game, q: PlayerId) -> u32 {
    g.player(q).perms.iter().filter(|&&m| !g.perm(m).phased && has_type(g, m, "faerie")).count() as u32
}

/// (generic, pips) a counterspell costs against this spell (Brush Off: {1}{U} against an instant or sorcery;
/// Wizard's Retort: {1} less while q controls a Wizard)
pub fn counter_cost(g: &Game, ctr: CardId, spell: Option<CardId>, q: impl Into<Option<PlayerId>>) -> Cost {
    let q = q.into();
    let (gn, pips) = counter_cost_base(g, ctr, spell, q);
    let Some(q) = q else { return Cost::new(gn, pips) };
    if let Some(price) = emblem_counter_cost(g, q, ctr, gn) {
        return price;
    }
    // Every counter's chosen base cost uses the same taxes, reductions, mana minimum and symbol choices.
    crate::human::legal::quoted(g, q, ctr, |g| crate::engine::mana::cost_of_alt(g, q, ctr, gn, &pips))
}

/// Tamiyo's emblem replaces the mana cost only: an additional cost is still paid (CR 118.9d)
fn emblem_counter_cost(g: &Game, q: PlayerId, ctr: CardId, gn: u32) -> Option<Cost> {
    let pl = g.player(q);
    if !pl.hand.contains(&ctr) || !pl.emblems.contains(&"tamiyo") {
        return None;
    }
    let extra = match &*g.db.get(ctr).name {
        "Louisoix's Sacrifice" => 2,
        "Phantom Interference" => gn,
        _ => 0,
    };
    Some(crate::engine::mana::cost_of_free_with_extra(g, q, ctr, extra, ""))
}

/// The price ctr's caster pays for it: `counter_cost`, but the AI takes Mental Misstep's 2 life over its {U} when it can
/// pay either (its life floor, a locked total, taxes and Trinisphere as for any price).
fn counter_price(g: &Game, ctr: CardId, spell: Option<CardId>, q: PlayerId) -> Cost {
    if g.db.get(ctr).tags.has(Tag::Misstep) && !crate::human::is_human(g, q) {
        let (gn, pips) = counter_cost_base(g, ctr, spell, Some(q));
        if emblem_counter_cost(g, q, ctr, gn).is_none() {
            return crate::engine::mana::cost_of_alt_by_life(g, q, ctr, gn, &pips);
        }
    }
    counter_cost(g, ctr, spell, Some(q))
}

fn counter_cost_base(g: &Game, ctr: CardId, spell: Option<CardId>, q: Option<PlayerId>) -> (u32, String) {
    let d = g.db.get(ctr);
    if d.tag(Tag::Brushoff) && spell.is_some_and(|s| g.db.get(s).instant || g.db.get(s).sorcery) {
        return (1, "U".into());
    }
    if &*d.name == "Disrupting Shoal"
        && let Some(s) = spell
    {
        // {X}{U}{U}: X = the spell's mana value, or what its caster chose
        return (g.aim_x.map_or_else(|| stack_mv(g, s), |x| x.max(0) as u32), d.pips.to_string());
    }
    if &*d.name == "Louisoix's Sacrifice" {
        return (d.generic + 2, d.pips.to_string()); // the additional cost: pay {2} (or sacrifice a legendary creature)
    }
    if &*d.name == "Phantom Interference" {
        // spree: the counter mode costs {1} more (the Spirit mode: {3}; the AI's in bulk_blue::spree_cost, a person's
        // chosen as they cast it, `human::modes`)
        let spirit = g.person_modes.as_ref().is_some_and(|m| m.mode == Some("spirit"));
        return (if spirit { 4 } else { 1 }, "U".into());
    }
    if &*d.name == "Wizard's Retort"
        && q.is_some_and(|q| {
            g.player(q).perms.iter().any(|&m| g.is_creature(m) && !g.perm(m).phased && has_type(g, m, "wizard"))
        })
    {
        return (d.generic.saturating_sub(1), d.pips.to_string());
    }
    (d.generic, d.pips.to_string())
}

/// a blue card, for "exile a blue card from your hand" (Force of Will, Force of Negation, Snapback ...): a {U} in its
/// cost, a Phyrexian {U/P} (Gitaxian Probe, whose cost has no plain {U}), or blue among its colours (hybrid). A devoid
/// card has no colour, whatever its cost (CR 702.114a)
pub fn blue_card(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    !d.has_kw("devoid") && (d.pips.contains('U') || d.phyrexian.contains('U') || d.colors.has('U'))
}

fn blue_in_hand(g: &Game, q: PlayerId, except: CardId) -> Vec<CardId> {
    g.player(q).hand.iter().copied().filter(|&x| x != except && blue_card(g, x)).collect()
}

/// Pact of Negation is only free if {3}{U}{U} (for each pact still owed) can be paid at the next upkeep. Tier 0-5: five
/// lands, as always. Tier 6: also two lands that make blue, and five lands per pact (a lost game to a missed upkeep
/// was the single biggest leak of the cEDH decks that run it).
fn pact_affordable(g: &Game, q: PlayerId) -> bool {
    let lands = g.player(q).lands.len();
    if !crate::impls::t6_plans::is_t6(g, q) {
        return lands >= 5;
    }
    let blue = g.player(q).lands.iter().filter(|&&l| crate::engine::mana::land_colors_added(g, q, l).has('U')).count();
    lands >= 5 * (1 + g.player(q).pacts as usize) && blue >= 2
}

/// the counterspell on top of q's library that a cast-from-the-top permission lets q cast (Mystic Forge: an artifact or
/// colourless card). It is cast like a hand card for the response windows, from the library (`cast_counter_spell`).
pub fn counter_on_top(g: &Game, q: PlayerId) -> Option<CardId> {
    crate::impls::karn_engines::forge_top_card(g, q).filter(|&c| g.db.get(c).tag(Tag::Ctr))
}

/// the counterspell q would use against c, if any (the hand, and the top of the library under a Mystic Forge)
pub fn pick_counter(g: &Game, q: PlayerId, c: CardId) -> Option<CardId> {
    pick_counter_only(g, q, c, None)
}

/// `pick_counter`, limited to the counterspell of that name (Mindbreak Trap, the one answer to a Veiled spell)
pub fn pick_counter_only(g: &Game, q: PlayerId, c: CardId, only: Option<&str>) -> Option<CardId> {
    pick_for(g, q, c, topmost(g, c), only)
}

/// `pick_counter_only` for the spell that is stack item `it`
pub fn pick_counter_at(g: &Game, q: PlayerId, it: &StackItem, only: Option<&str>) -> Option<CardId> {
    pick_for(g, q, it.card?, Some(it), only)
}

/// the counterspell q would cast at a spell with card c; `it`: the spell on the stack it would be aimed at
fn pick_for(g: &Game, q: PlayerId, c: CardId, it: Option<&StackItem>, only: Option<&str>) -> Option<CardId> {
    pick_counter_where(g, q, c, it, only, |_| true)
}

/// the counterspell the AI would actually spend on spell `it` now: not one that can't do anything to it (Perplex, "unless
/// its controller discards their hand", when that hand is empty)
fn pick_useful(g: &Game, q: PlayerId, it: &StackItem, only: Option<&str>) -> Option<CardId> {
    let empty = g.player(it.controller).hand.is_empty();
    pick_counter_where(g, q, it.card?, Some(it), only, |ctr| !(empty && &*g.db.get(ctr).name == "Perplex"))
}

fn pick_counter_where(
    g: &Game,
    q: PlayerId,
    c: CardId,
    it: Option<&StackItem>,
    only: Option<&str>,
    use_it: impl Fn(CardId) -> bool,
) -> Option<CardId> {
    let mut best: Option<CardId> = None;
    let top = counter_on_top(g, q);
    let mut loose = false; // best is a pitch (Force of Will) or alternative-cost pick: any counter paid in mana beats it
    let cheaper = |best: Option<CardId>, ctr: CardId| best.is_none_or(|b| g.db.get(ctr).cmc < g.db.get(b).cmc);
    // --- gycast P2c: the counterspells the graveyard lets q cast come first (a tie in mana value goes to the card that is not
    // taken out of the hand)
    let gy = gycast::gy_counters(g, q);
    let cands: Vec<CardId> = gy.iter().map(|x| x.0).chain(g.player(q).hand.iter().copied()).chain(top).collect();
    for &ctr in &cands {
        let gp = gy.iter().find(|x| x.0 == ctr).map(|x| &x.1);
        let zone = match gp {
            Some(gp) => gycast::gyp_zone(gp),
            None if g.player(q).hand.contains(&ctr) => "hand",
            None => "lib",
        };
        let d = g.db.get(ctr);
        if only.is_some_and(|n| &*d.name != n) {
            continue;
        }
        // the AI's Shoal has X = the spell's mana value, paid or pitched: under Void Winnower only an odd one
        if &*d.name == "Disrupting Shoal"
            && !crate::human::is_human(g, q)
            && !crate::impls::t45_chulane_kinnan::winnower_x_ok(g, q, ctr, stack_mv(g, c) as i32)
        {
            continue;
        }
        let t = &d.tags;
        if !crate::ai::rules::followup_ok(g, q, ctr) {
            continue; // --- phase4-rules: a Pact whose upkeep (with every debt owed) can't be paid
        }
        if &*d.name == RETURNS_ON_ENTER && g.settings.counter_threshold(g.player(q).key).is_none() && !t.has(Tag::Ctr) {
            let cost = counter_cost(g, ctr, Some(c), q);
            if crate::engine::mana::can_pay_price(g, q, ctr, &cost, false)
                && castable(g, q, ctr, zone)
                && cheaper(best, ctr)
            {
                best = Some(ctr);
            }
            continue;
        }
        let takes = it.map_or_else(|| counter_ok_by(g, q, ctr, c), |it| counter_ok_item(g, q, ctr, it));
        if !t.has(Tag::Ctr) || !takes || !additional_counter_cost_ok(g, q, ctr) {
            continue;
        }
        if !use_it(ctr) {
            continue;
        }
        if g.cast_checks() && !castable(g, q, ctr, zone) {
            continue;
        }
        // the free modes pay the cost increases (Defense Grid) in mana: `altcost::tax`, 0 when nothing taxes spells
        // (asked only of a card that has such a mode: it walks the board)
        let taxed_ok = || altcost::tax_payable(g, q, ctr);
        if gp.is_some_and(gycast::counter_mana_only) {
            // a flashback mark: the mana cost only, no alternative cost
            let cost = counter_cost(g, ctr, Some(c), q);
            if crate::engine::mana::can_pay_price(g, q, ctr, &cost, false) && (cheaper(best, ctr) || loose) {
                best = Some(ctr);
                loose = false;
            }
            continue;
        }
        if t.has(Tag::Fierce) && commander_out(g, q) && taxed_ok() {
            return Some(ctr); // Fierce Guardianship: free with your commander out
        }
        if t.has(Tag::Pact) && pact_affordable(g, q) && taxed_ok() {
            return Some(ctr); // Pact of Negation: free now, {3}{U}{U} next upkeep
        }
        if t.has(Tag::Pact) && crate::impls::t6_plans::is_t6(g, q) {
            continue; // Tier 6: a Pact whose upkeep can't be paid is not cast (the {0} cost fell through to `can_pay` below)
        }
        if t.has(Tag::Misstep) {
            let cost = counter_price(g, ctr, Some(c), q);
            if crate::engine::mana::price_life(g, q, ctr, &cost) > 0
                && crate::engine::mana::can_pay_price(g, q, ctr, &cost, false)
            {
                return Some(ctr); // Mental Misstep: its mana paid with 2 life
            }
        }
        if t.has(Tag::Fon) && g.active != Some(q) && !blue_in_hand(g, q, ctr).is_empty() && taxed_ok() {
            return Some(ctr); // Force of Negation: free on others' turns
        }
        // one with no other way of paying can't displace a cheaper pick: not priced
        if !t.has(Tag::Free) && altcost::slot(g, ctr).is_none() && !cheaper(best, ctr) && !loose {
            continue;
        }
        let cost = counter_cost(g, ctr, Some(c), q);
        if t.has(Tag::Free) {
            // the alternative cost takes 1 life
            let pitch = !blue_in_hand(g, q, ctr).is_empty() && may_pay_life(g, q, 1);
            if (pitch && taxed_ok() || crate::engine::mana::can_pay_price(g, q, ctr, &cost, false)) && best.is_none() {
                best = Some(ctr);
                loose = true;
            }
            continue;
        }
        if altcost::use_alt(g, q, ctr, Some(c), &cost) {
            // an alternative cost (Daze, Flare of Denial, Disrupting Shoal, Mindbreak Trap): taken at once when it gives
            // up nothing, else (the mana cost can't be paid) like a Force of Will pitch
            if altcost::lost(g, q, ctr, Some(c)) <= 0.0 {
                return Some(ctr);
            }
            if best.is_none() {
                best = Some(ctr);
                loose = true;
            }
            continue;
        }
        if crate::engine::mana::can_pay_price(g, q, ctr, &cost, false) && (cheaper(best, ctr) || loose) {
            best = Some(ctr);
            loose = false;
        } else if &*d.name == "Louisoix's Sacrifice"
            && !crate::human::is_human(g, q)
            && best.is_none()
            && louisoix_instead(g, q, ctr, Some(c)).is_some()
        {
            best = Some(ctr);
            loose = true; // it costs a creature: any counter paid in mana beats it
        }
    }
    best
}

/// counterspell c costs q no mana right now: Force of Will-style pitch counters, or Fierce Guardianship (and kin)
/// while q controls its commander
pub fn free_counter(g: &Game, q: PlayerId, c: CardId) -> bool {
    let t = &g.db.get(c).tags;
    t.has(Tag::Free)
        || (t.has(Tag::Fierce) && commander_out(g, q))
        || (altcost::slot(g, c).is_some()
            && altcost::tax(g, q, c) == 0
            && altcost::lost(g, q, c, None) <= 0.0
            && altcost::available(g, q, c, None)) // Mindbreak Trap's free mode
}

/// the alternative cost a person may pay for counterspell ctr instead of its mana now, as a label (None: none, or its
/// taxes can't be paid)
pub fn counter_alt_label(g: &Game, q: PlayerId, ctr: CardId, spell: Option<CardId>) -> Option<String> {
    counter_alt_open(g, q, ctr, spell).filter(|_| altcost::tax_payable(g, q, ctr))
}

/// `counter_alt_label` without the taxes, for a caller that asks about them itself
pub fn counter_alt_open(g: &Game, q: PlayerId, ctr: CardId, spell: Option<CardId>) -> Option<String> {
    if g.waived == Some((q, ctr)) {
        return None; // cast without paying its mana cost: no other alternative cost (CR 118.9a)
    }
    let t = &g.db.get(ctr).tags;
    let blues = !blue_in_hand(g, q, ctr).is_empty();
    if t.has(Tag::Fierce) && commander_out(g, q) {
        return Some("cast it without paying its mana cost (you control your commander)".into());
    }
    if t.has(Tag::Pact) {
        return Some("free now; pay {3}{U}{U} at your next upkeep or lose the game".into());
    }
    // (a person pays life only from a total that has it and can change: CR 119.4, 119.8)
    let life = |n: i32| !crate::human::is_human(g, q) || crate::engine::mana::can_pay_life(g, q, n);
    if t.has(Tag::Misstep) && g.player(q).life >= 2 && life(2) {
        return Some("pay 2 life instead of {U}".into());
    }
    if t.has(Tag::Fon) && g.active != Some(q) && blues {
        return Some("exile a blue card from your hand instead (not your turn)".into());
    }
    if t.has(Tag::Free) && blues && life(1) {
        return Some("exile a blue card from your hand and pay 1 life instead".into());
    }
    if altcost::slot(g, ctr).is_some() && altcost::open(g, q, ctr, spell) {
        return Some("its alternative cost".into()); // Daze, Mindbreak Trap ...
    }
    None
}

/// practice mode: a person chose to pay counterspell ctr's alternative cost (`counter_alt_label`) rather than its
/// mana. True if paid. The AI's `pay_counter` is unchanged.
pub fn pay_counter_alt(g: &mut Game, q: PlayerId, ctr: CardId, spell: Option<CardId>) -> Res<bool> {
    let t = g.db.get(ctr).tags.clone();
    let what = g.db.get(ctr).name.to_string();
    let pitch = |g: &mut Game| -> Res<bool> {
        let blues = blue_in_hand(g, q, ctr);
        if blues.is_empty() {
            return Ok(false);
        }
        let x = crate::human::cards::pick_blue(g, q, &blues, &what)?;
        let pl = g.player_mut(q);
        let i = pl.hand.iter().position(|&c| c == x).unwrap();
        pl.hand.remove(i);
        pl.exile.push(x);
        Ok(true)
    };
    if t.has(Tag::Fierce) && commander_out(g, q) {
        return altcost::pay_tax(g, q, ctr).map(Paid::ok);
    }
    if t.has(Tag::Pact) {
        if !altcost::pay_tax(g, q, ctr)?.ok() {
            return Ok(false);
        }
        g.player_mut(q).pacts += 1;
        return Ok(true);
    }
    if t.has(Tag::Misstep) && crate::engine::mana::can_pay_life(g, q, 2) {
        if !altcost::pay_tax(g, q, ctr)?.ok() {
            return Ok(false);
        }
        lose_life(g, q, 2, Some(q), "other", None)?;
        return Ok(true);
    }
    if t.has(Tag::Fon) && g.active != Some(q) {
        return Ok(altcost::pay_tax(g, q, ctr)?.ok() && pitch(g)?);
    }
    if t.has(Tag::Free) {
        if !(crate::engine::mana::can_pay_life(g, q, 1) && altcost::pay_tax(g, q, ctr)?.ok() && pitch(g)?) {
            return Ok(false);
        }
        lose_life(g, q, 1, Some(q), "other", None)?;
        return Ok(true);
    }
    if altcost::slot(g, ctr).is_some() {
        return altcost::pay_alt(g, q, ctr, spell).map(Paid::ok);
    }
    Ok(false)
}

/// pay counterspell ctr's cost (or its alternative cost) against spell; true if paid
pub fn pay_counter(g: &mut Game, q: PlayerId, ctr: CardId, spell: Option<CardId>) -> Res<bool> {
    pay_counter_mode(g, q, ctr, spell, false, false)
}

/// `pay_counter`; `mana_only`: the card's mana cost and no alternative cost (a counterspell cast from the graveyard with the
/// flashback a mark gave it). `prepaid`: a person already paid its price from their pool, so only the additional cost is left
pub fn pay_counter_mode(
    g: &mut Game,
    q: PlayerId,
    ctr: CardId,
    spell: Option<CardId>,
    mana_only: bool,
    prepaid: bool,
) -> Res<bool> {
    if !additional_counter_cost_ok(g, q, ctr) {
        return Ok(false);
    }
    let prev = g.pay_for.replace(ctr);
    let result = pay_counter_inner(g, q, ctr, spell, mana_only, prepaid);
    g.pay_for = prev;
    result
}

/// can q pay counterspell ctr's additional cost (Deprive: return a land they control)? "Sacrifice or pay" (Louisoix's
/// Sacrifice) is part of its price
pub fn additional_counter_cost_ok(g: &Game, q: PlayerId, ctr: CardId) -> bool {
    crate::engine::cast::sac_or_pay(g, ctr).is_some() || crate::engine::cast::extra_payable(g, q, ctr)
}

fn pay_counter_inner(
    g: &mut Game,
    q: PlayerId,
    ctr: CardId,
    spell: Option<CardId>,
    mana_only: bool,
    prepaid: bool,
) -> Res<bool> {
    if prepaid {
        return Ok(true); // practice mode: paid from the person's pool
    }
    if mana_only {
        // the mana cost through the pipeline; a Phyrexian symbol it left out because the mana was missing (Mental Misstep's
        // {U/P}: not a second alternative cost, CR 107.4f) is paid with 2 life, after the mana
        let cost = crate::impls::bulk_blue::spree_cost(g, q, ctr, counter_price(g, ctr, spell, q));
        return crate::engine::mana::pay_price(g, q, ctr, &cost, false).map(Paid::ok);
    }
    let t = g.db.get(ctr).tags.clone();
    // a cast without paying the mana cost still pays the cost increases (Defense Grid): `altcost::tax`
    let tax_free_cast = (t.has(Tag::Fierce) && commander_out(g, q))
        || t.has(Tag::Pact)
        || (t.has(Tag::Fon) && g.active != Some(q) && !blue_in_hand(g, q, ctr).is_empty());
    if tax_free_cast && !altcost::pay_tax(g, q, ctr)?.ok() {
        return Ok(false);
    }
    if t.has(Tag::Fierce) && commander_out(g, q) {
        return Ok(true); // cast without paying its mana cost
    }
    if t.has(Tag::Pact) {
        g.player_mut(q).pacts += 1; // pay {3}{U}{U} at the next upkeep or lose
        return Ok(true);
    }
    let pitch = |g: &mut Game, blues: Vec<CardId>| -> Res {
        // the least useful blue card (a person picks: play/cards.pick_blue)
        let mut x =
            crate::engine::zones::min_by(&blues, |c| crate::engine::tutors::card_worth(g, q, c, false)).unwrap();
        if crate::human::is_human(g, q) {
            let what = g.db.get(ctr).name.to_string();
            x = crate::human::cards::pick_blue(g, q, &blues, &what)?;
        }
        let pl = g.player_mut(q);
        let i = pl.hand.iter().position(|&c| c == x).unwrap();
        pl.hand.remove(i);
        pl.exile.push(x);
        Ok(())
    };
    if t.has(Tag::Fon) && g.active != Some(q) && !blue_in_hand(g, q, ctr).is_empty() {
        let b = blue_in_hand(g, q, ctr);
        pitch(g, b)?;
        return Ok(true);
    }
    let cost = counter_price(g, ctr, spell, q);
    if t.has(Tag::Free) && !crate::engine::mana::can_pay_price(g, q, ctr, &cost, false) {
        let blues = blue_in_hand(g, q, ctr);
        if blues.is_empty() || !may_pay_life(g, q, 1) || !altcost::pay_tax(g, q, ctr)?.ok() {
            return Ok(false);
        }
        pitch(g, blues)?;
        lose_life(g, q, 1, Some(q), "other", None)?;
        return Ok(true);
    }
    if altcost::use_alt(g, q, ctr, spell, &cost) {
        return altcost::pay_alt(g, q, ctr, spell).map(Paid::ok); // Daze, Flare of Denial, Disrupting Shoal, Mindbreak Trap
    }
    let price = crate::impls::bulk_blue::spree_cost(g, q, ctr, cost);
    if &*g.db.get(ctr).name == "Louisoix's Sacrifice"
        && !crate::human::is_human(g, q)
        && !crate::engine::mana::can_pay_price(g, q, ctr, &price, false)
        && let Some(m) = louisoix_instead(g, q, ctr, spell)
    {
        // the other additional cost: sacrifice a legendary creature instead of paying {2}
        let cost = sacrifice_cost(g, q, ctr);
        if !crate::engine::mana::pay_price(g, q, ctr, &cost, false)?.ok() {
            return Ok(false);
        }
        crate::glog!(g, "    {} sacrifices {} to Louisoix's Sacrifice", g.player(q).name, g.perm(m).name);
        die(g, m, "sac")?;
        return Ok(true);
    }
    crate::engine::mana::pay_price(g, q, ctr, &price, false).map(Paid::ok)
}

/// the legendary creature the AI q sacrifices for Louisoix's Sacrifice instead of paying its {2}, when the rest of the
/// cost can be paid: one worth less than the spell it counters
fn louisoix_instead(g: &Game, q: PlayerId, ctr: CardId, spell: Option<CardId>) -> Option<PermId> {
    let c = spell?;
    crate::impls::t6_counters::louisoix_fodder(g, q, ctr, spell_of(g, c).map_or(0.0, |x| x.imp))
}

/// Louisoix's Sacrifice's mana when a creature is the additional cost: {U} with the taxes, the minimum once
pub fn sacrifice_cost(g: &Game, q: PlayerId, ctr: CardId) -> Cost {
    crate::engine::mana::cost_of(g, q, ctr)
}

/// may q pay `n` life for a cost? A person may pay any life they have (CR 119.4); the AI never its last
fn may_pay_life(g: &Game, q: PlayerId, n: i32) -> bool {
    if crate::human::is_human(g, q) {
        return crate::engine::mana::can_pay_life(g, q, n);
    }
    crate::ai::guards::can_pay_away(g, q, n)
}

/// --- gycast P2c: run a counterspell's payment (a Force of Will's life, a Phyrexian symbol's life) so that a trigger it causes
/// waits in the queue until the spell is on the stack, then goes on the stack above it (CR 601.2i, 603.3): Emet-Selch's trigger
/// from an opponent's life payment can then counter the spell that caused it
pub fn paying<T>(g: &mut Game, f: impl FnOnce(&mut Game) -> Res<T>) -> Res<T> {
    g.resolving += 1;
    let r = f(g);
    g.resolving -= 1;
    r
}

/// q casts counterspell ctr at stack item `target`. It goes on the stack (players may respond, the target's caster
/// can counter it back), and on resolution counters the target if it's still there. True if it was cast.
pub fn cast_counter_spell(g: &mut Game, q: PlayerId, ctr: CardId, target: u32) -> Res<bool> {
    cast_counter_spell_with(g, q, ctr, target, &[])
}

/// `cast_counter_spell` with a person's further targets: the other spells they chose for Mindbreak Trap ("exile any
/// number of target spells"), beside `target`. The AI has none: its Trap exiles every spell that is not its own.
pub fn cast_counter_spell_with(g: &mut Game, q: PlayerId, ctr: CardId, target: u32, also: &[u32]) -> Res<bool> {
    let mark = g.trig_queue.len();
    let cast = CounterCast { target, also, prepaid: false, chosen_x: None, modes: None, mark };
    cast_counter_from(g, q, ctr, None, cast)
}

/// `cast_counter_spell_with` for a person's cast, which pays before the spell is cast. `x`: the X they paid for
/// (Disrupting Shoal). `gp`: the graveyard permission the costs were paid under. `mark`: how long the trigger queue was
/// before the payment, so that what the payment triggered goes on the stack above the spell too
#[allow(clippy::too_many_arguments)]
pub fn cast_counter_spell_paid(
    g: &mut Game,
    q: PlayerId,
    ctr: CardId,
    target: u32,
    also: &[u32],
    x: Option<i32>,
    gp: Option<gycast::Gyp>,
    mark: usize,
) -> Res<bool> {
    let cast = CounterCast { target, also, prepaid: true, chosen_x: x, modes: None, mark };
    cast_counter_from(g, q, ctr, gp, cast)
}

/// the cast of counterspell ctr, from wherever it is: the hand, the top of the library or the graveyard
fn cast_counter_from(g: &mut Game, q: PlayerId, ctr: CardId, gp: Option<gycast::Gyp>, cast: CounterCast) -> Res<bool> {
    if gp.is_none() && !g.player(q).hand.contains(&ctr) && counter_on_top(g, q) == Some(ctr) {
        // cast from the top of the library (Mystic Forge): it is a hand card while it is cast, and goes back on top if it
        // is not cast after all
        g.player_mut(q).library.pop();
        g.player_mut(q).hand.push(ctr);
        crate::glog!(
            g,
            "    {} casts {} from the top of the library (Mystic Forge)",
            g.player(q).name,
            g.db.get(ctr).name
        );
        let r = cast_counter_spell_core(g, q, ctr, None, cast);
        if !matches!(r, Ok(true))
            && let Some(i) = g.player(q).hand.iter().position(|&x| x == ctr)
        {
            g.player_mut(q).hand.remove(i);
            g.player_mut(q).library.push(ctr);
        }
        return r;
    }
    // --- gycast P2c: a counterspell the graveyard lets q cast (`gycast::counter_permission`)
    let gp = gp.or_else(|| if g.player(q).hand.contains(&ctr) { None } else { gycast::counter_permission(g, q, ctr) });
    cast_counter_spell_core(g, q, ctr, gp, cast)
}

/// a counterspell's payment starts its own record of the mana spent (a person's counterspell already paid from the pool
/// keeps the one it made)
fn start_record(g: &mut Game) {
    crate::engine::cast::clear_mana_record(g);
    g.spree_paid = false;
}

/// the cast triggers of counterspell ctr, which read what was spent on it (`cast::spent_record`)
fn counter_on_cast(g: &mut Game, q: PlayerId, ctr: CardId, (spent, colored): (u32, bool)) -> Res {
    let outer = g.cur_paid.replace((ctr, spent, colored));
    let r = on_cast(g, q, ctr);
    g.cur_paid = outer;
    r
}

/// the cast of counterspell ctr at stack item `target`: from the hand (`gp` None, the card is in it) or from the graveyard
/// under permission `gp`. A graveyard cast pays the card's cost while it is still in the graveyard (Emet-Selch's {2} is read
/// there), writes what the way carries (the once-each-turn stamp, exile instead) into the spell's `Ctx`, and sends the card
/// to exile where it would reach the graveyard: when it resolves, and when it is countered (unless the counter sends it
/// elsewhere, `cast::countered_to_zone`)
fn cast_counter_spell_core(
    g: &mut Game,
    q: PlayerId,
    ctr: CardId,
    gp: Option<gycast::Gyp>,
    mut cast: CounterCast,
) -> Res<bool> {
    // Mystic Confluence's modes are taken here, before anyone else can act, so no other cast ever sees them (a person's
    // own; another seat's wait)
    let held = g.confluence.take();
    let (modes, theirs) = if crate::human::is_human(g, q) { (held, None) } else { (None, held) };
    cast.modes = modes;
    let r = counter_cast(g, q, ctr, gp, cast);
    g.confluence = theirs;
    r
}

/// what one cast of a counterspell was given (`cast_counter_spell_core`)
struct CounterCast<'a> {
    target: u32,
    also: &'a [u32],
    prepaid: bool,
    chosen_x: Option<i32>,
    modes: Option<(u32, Vec<PermId>, u32)>,
    mark: usize,
}

fn counter_cast(g: &mut Game, q: PlayerId, ctr: CardId, gp: Option<gycast::Gyp>, cast: CounterCast) -> Res<bool> {
    let CounterCast { target, also, prepaid, chosen_x, modes, mark } = cast;
    // (nothing else is waiting when nothing is resolving: whatever is queued is this cast's)
    let mark = if g.resolving == 0 { 0 } else { mark };
    // (a refusal before the payment leaves no trigger waiting: `paying` may have held one for a person's payment)
    let Some(t) = item(g, target).cloned() else {
        flush_if_idle(g)?;
        return Ok(false);
    };
    if (gp.is_none() && !g.player(q).hand.contains(&ctr)) || (gp.is_some() && !g.player(q).gy.contains(&ctr)) {
        flush_if_idle(g)?;
        return Ok(false);
    }
    let mana_only = gp.as_ref().is_some_and(gycast::counter_mana_only);
    // Deprive's land and the like; "sacrifice or pay" (Louisoix's Sacrifice) is paid in `counter_cost`, or by a person
    // who chose the sacrifice (`human::cast_counterspell`)
    let extra = crate::engine::cast::sac_or_pay(g, ctr).is_none() && crate::engine::cast::has_extra_cost(g, ctr);
    if extra && !crate::engine::cast::extra_payable(g, q, ctr) {
        flush_if_idle(g)?;
        return Ok(false);
    }
    // what is recorded from here is this spell's (a price already paid was recorded as it was paid)
    if !prepaid {
        start_record(g);
    }
    // (a price already paid still leaves the additional costs: Deprive's land)
    // (a pitch to Disrupting Shoal made while paying sets its X)
    let (paid, chosen_x) = aimed_at(g, target, chosen_x, |g| {
        let paid = paying(g, |g| pay_counter_mode(g, q, ctr, t.card, mana_only, prepaid));
        (paid, g.aim_x)
    });
    if !paid? {
        g.spree_paid = false;
        flush_if_idle(g)?;
        return Ok(false);
    }
    let spree = std::mem::take(&mut g.spree_paid); // Phantom Interference: the Spirit mode too, paid with it
    if spree {
        crate::glog!(g, "    {} also chooses the Spirit mode", g.player(q).name);
    }
    let name = g.db.get(ctr).name.to_string();
    // a creature that counters (or returns a spell) with an ability of its own is a creature spell that targets nothing
    let on_enter = ETB_COUNTERS.contains(&&*name) || name == RETURNS_ON_ENTER;
    let on_cast_trigger = name == CAST_COUNTER;
    let mut ctx = Ctx { counter: Some(target), spells: also.to_vec(), extra_paid: true, ..Ctx::default() };
    (ctx.mana_spent, ctx.mana_colored) = crate::engine::cast::take_mana_record(g, q);
    if extra {
        crate::engine::cast::pay_extra_cost(g, q, ctr, &mut ctx)?;
    }
    if on_enter || on_cast_trigger {
        ctx.counter = None;
        ctx.aim = on_enter.then_some(target);
    }
    // storm: the spells cast this turn before this one, by anyone (CR 702.40a)
    let storm = (name == "Flusterstorm").then(|| g.players.iter().map(|x| casts_this_turn(g, x.id)).sum::<i32>());
    if &*g.db.get(ctr).name == "Disrupting Shoal" {
        // its own mana value on the stack is X + 2
        ctx.x = chosen_x.unwrap_or_else(|| t.card.map_or(0, |s| spell_mv(g, s, t.ctx.x)) as i32);
    }
    if let Some(m) = g.person_modes.take() {
        (ctx.mode, ctx.perms, ctx.kicks, ctx.victim) = (m.mode, m.perms, m.kicks, m.victim);
    }
    // a person's Mystic Confluence: the creatures it returns are targets too
    if let Some(m) = &modes
        && !m.1.is_empty()
    {
        let on = crate::human::confluence::targets_on(g, q, m);
        (ctx.target, ctx.perms, ctx.modes, ctx.slots, ctx.announced) = (on.target, on.perms, on.modes, on.slots, true);
    }
    let zone = match &gp {
        None => "hand",
        Some(gp) => {
            let st = g.turn_stamp();
            let pl = g.player_mut(q);
            let i = pl.gy.iter().position(|&c| c == ctr).unwrap();
            pl.gy.remove(i);
            pl.gy_left = Some(st); // Living History
            ctx.gy_exile = true;
            if let gycast::Gyp::Way(w) = gp {
                gycast::commit(w, &mut ctx);
                crate::impls::snapcaster::forget(g, q, ctr); // a new object: no mark, no Vohar grant left for it
            }
            gycast::spend(g, &ctx);
            // Yawgmoth's Will only replaces a move to the graveyard (a Memory Lapse or a remand still wins), like a way: the
            // zone "gy" is flashback's, which exiles from the stack whatever the counter says
            if matches!(gp, gycast::Gyp::Yawg) { "mgy" } else { gycast::gyp_zone(gp) }
        }
    };
    if gp.is_none() {
        let pl = g.player_mut(q);
        let i = pl.hand.iter().position(|&c| c == ctr).unwrap();
        pl.hand.remove(i);
        // another player's card held to be cast (Gonti's kind, a free cast out of their exile): it stays theirs
        ctx.owner = pl.stolen.shift_remove(&ctr).filter(|&o| o != q).or(ctx.owner);
    }
    if g.player(q).life <= 0 {
        crate::engine::life::check_state(g)?; // the payment was the last of their life
    }
    if !g.player(q).alive {
        return Ok(true); // their spells leave the game with them (CR 800.4a)
    }
    let pl = g.player_mut(q);
    pl.spells_this_turn += 1;
    pl.stat("counters_cast", 1);
    pl.cast_names.insert(ctr);
    crate::glog!(
        g,
        "    {} casts {} at {}",
        g.player(q).name,
        g.db.get(ctr).name,
        t.card.map_or("an ability".into(), |c| g.db.get(c).name.to_string())
    );
    let spell = crate::impls::faces::cast_as(g, ctr, &ctx); // Spite, not Spite // Malice
    let name = g.db.get(spell).name.to_string();
    // the spell goes on the stack, then its cast triggers above it (CR 601.2a, 601.2i): Hope-Ender Coatl's reads what
    // it was meant to counter from the cast
    let imp = if on_cast_trigger { spell_imp(g, q, spell, &ctx).0 } else { t.imp.max(6.0) };
    let mut as_cast = ctx.clone();
    as_cast.aim = as_cast.aim.or(on_cast_trigger.then_some(target));
    let it = new_item(g, q, Some(spell), ctx.clone(), zone, imp, StackKind::Spell, name);
    let id = push_item(g, it);
    let outer = g.cur_cast.replace((spell, as_cast, zone));
    let triggered = on_cast(g, q, spell);
    g.cur_cast = outer;
    triggered?;
    flush_since(g, mark)?;
    // --- card-models-2: its target may have been changed (Redirect Lightning)
    let out = match storm {
        Some(n) => storm_window(g, q, id, n)?,
        None => window_pushed(g, q, id, false)?,
    };
    if !g.player(out.controller).alive {
        return Ok(true); // its controller left the game, and the spell with them
    }
    if !out.countered {
        let target = out.ctx.counter.unwrap_or(target);
        // a person's Mindbreak Trap exiles the spells they chose; the AI's exiles every other spell that is not its own
        let chosen =
            (crate::human::is_human(g, q) && &*g.db.get(ctr).name == "Mindbreak Trap").then_some(&out.ctx.spells[..]);
        // (Commandeer: its new controller's counterspell; the card stays its owner's)
        let own_x = (&*g.db.get(ctr).name == "Disrupting Shoal").then_some(out.ctx.x);
        let was_legal =
            item(g, target).is_some_and(|x| !x.countered && target_still_legal(g, out.controller, ctr, own_x, x));
        // (a spell whose only target is gone or illegal does nothing at all, CR 608.2b)
        if spree && was_legal {
            crate::impls::bulk_blue::spirit_token(g, out.controller)?;
        }
        if !on_enter && !on_cast_trigger {
            // (returned: those of its targets still legal, changed ones included)
            g.confluence = match modes {
                Some(mut m) => {
                    let now = crate::impls::slotted::resolving(g, out.controller, ctr, &out.ctx)?;
                    m.1 = now.iter().flat_map(|x| x.slots.iter().filter_map(|y| y.0)).collect();
                    Some(m)
                }
                None => None,
            };
            let resolved = resolve_counter_x(g, out.controller, ctr, target, chosen, own_x);
            g.confluence = None;
            resolved?;
        }
        if out.ctx.mode.is_some() {
            crate::human::modes::after_counter(g, out.controller, ctr, &out.ctx, was_legal)?;
        }
        if gp.is_some() {
            g.player_mut(q).exile.push(ctr); // exiled instead of the graveyard (an instant or sorcery, never a creature)
        } else if g.db.get(ctr).creature {
            // Mystic Snake / Venser: the counter is a creature
            g.aim_intent = out.ctx.aim; // taken by `enter`, for this creature alone
            (g.entering_spent, g.entering_colored) = (out.ctx.mana_spent, out.ctx.mana_colored);
            let queued = g.trig_queue.len();
            enter(g, q, ctr, Enter { was_cast: true, orig: out.ctx.owner, ..Enter::default() })?;
            if g.resolving > 0 {
                // (a response made during a resolution: its enter triggers go above what it answers, not after that)
                flush_since(g, queued)?;
            }
        } else {
            g.player_mut(out.ctx.owner.unwrap_or(q)).gy.push(ctr);
        }
    } else {
        // countered itself: exile from a graveyard, else where the counter sends it (the graveyard for most)
        crate::engine::cast::countered_to_zone(g, q, ctr, zone, &out.ctx, out.countered_by)?;
    }
    Ok(true)
}

/// Venser, Shaper Savant: "when this enters, return target spell or permanent to its owner's hand"
pub const RETURNS_ON_ENTER: &str = "Venser, Shaper Savant";
/// creature counterspells whose counter is an enters ability: cast as creature spells, the target chosen as they enter
pub const ETB_COUNTERS: [&str; 3] = ["Mystic Snake", "Spellstutter Sprite", "Ertai Resurrected"];
/// the creature counterspell whose counter is a "when you cast this spell" trigger
pub const CAST_COUNTER: &str = "Hope-Ender Coatl";

/// the spell a creature's counter ability (o's card ctr) is aimed at as it is put on the stack: the one meant when it
/// was cast, while that is legal; else a person picks, and the AI takes the opponents' most important one. "Counter
/// target spell" is no "may": with only their own left, that one. None: no spell it can target
pub fn trigger_counter_target(g: &Game, o: PlayerId, ctr: CardId, aim: Option<u32>) -> Res<Option<u32>> {
    // (another spell of the same card is a spell like any other; o's own countering spell has left the stack, or the
    // card's restriction leaves it out)
    let cands: Vec<&StackItem> =
        g.stack.iter().rev().filter(|x| !x.countered && counter_ok_item(g, o, ctr, x)).collect();
    if let Some(x) = cands.iter().find(|x| Some(x.id) == aim) {
        return Ok(Some(x.id));
    }
    if cands.len() > 1 && crate::human::is_human(g, o) {
        let labels: Vec<String> =
            cands.iter().map(|x| format!("counter {}'s {}", g.player(x.controller).name, x.name)).collect();
        let prompt = format!("{}: counter which spell?", g.db.get(ctr).name);
        return Ok(Some(cands[crate::human::choices::choose_one(g, o, "target", &prompt, &labels)?].id));
    }
    let key = |x: &StackItem| {
        let theirs = if x.controller != o { 1000.0 } else { -2.0 * x.imp };
        theirs + value_seen_by(g, o, x) + if counterable(g, x) { 100.0 } else { 0.0 }
    };
    Ok(cands.iter().max_by(|a, b| key(a).total_cmp(&key(b))).map(|x| x.id))
}

/// The target of a copy of counterspell c that p controls: the original's while it is legal, or a new one p chooses
/// (CR 707.10c). The AI keeps a target that is an opponent's and else takes their most important spell; with nothing
/// else the copy keeps its target (and may fizzle). None: there is no spell it was or could be aimed at
pub fn copy_counter_target(g: &Game, p: PlayerId, c: CardId, was: Option<u32>) -> Res<Option<u32>> {
    let cands: Vec<&StackItem> = g.stack.iter().rev().filter(|x| !x.countered && counter_ok_item(g, p, c, x)).collect();
    let kept = cands.iter().find(|x| Some(x.id) == was);
    if crate::human::is_human(g, p) {
        let others: Vec<&&StackItem> = cands.iter().filter(|x| Some(x.id) != was).collect();
        if others.is_empty() {
            return Ok(was);
        }
        let keep = was.and_then(|t| item(g, t)).map_or("a spell that is gone".into(), |x| x.name.clone());
        let mut labels = vec![format!("keep the target: {keep}")];
        labels.extend(others.iter().map(|x| format!("{}'s {}", g.player(x.controller).name, x.name)));
        let prompt = format!("The copy of {}: choose its target", g.db.get(c).name);
        let pick = crate::human::choices::choose_one(g, p, "target", &prompt, &labels)?;
        return Ok(if pick > 0 { Some(others[pick - 1].id) } else { was });
    }
    if let Some(x) = kept.filter(|x| x.controller != p) {
        return Ok(Some(x.id));
    }
    let theirs = cands.iter().filter(|x| x.controller != p && counterable(g, x));
    Ok(theirs.max_by(|a, b| a.imp.total_cmp(&b.imp)).map(|x| x.id).or(was))
}

/// the spell or ability a countering creature was cast to counter, noted on the permanent as it entered
/// (`zones::enter`). Reading it takes nothing: an enters ability is run once in probe mode before it resolves
pub fn counter_aim(g: &Game, m: PermId) -> Option<u32> {
    match g.perm(m).data.get(DataKey::CounterAim) {
        Some(Val::Int(x)) => Some(*x as u32),
        _ => None,
    }
}

/// Hope-Ender Coatl's cast trigger resolves: the target was chosen as it went on the stack and is only rechecked (CR
/// 603.3d, 608.2b); gone or no longer legal, it does nothing
fn cast_counter_trigger(g: &mut Game, p: PlayerId, c: CardId, aim: u32) -> Res {
    if g.stack.iter().any(|x| x.id == aim && !x.countered && counter_ok_item(g, p, c, x)) {
        resolve_counter(g, p, c, aim)?;
    }
    Ok(())
}

/// the Flusterstorms on the stack aimed at item `target`, besides item `not`
fn aimed_copies(g: &Game, c: CardId, target: u32, not: u32) -> u32 {
    let at = |x: &&StackItem| x.id != not && !x.countered && x.card == Some(c) && x.ctx.counter == Some(target);
    g.stack.iter().filter(at).count() as u32
}

/// CR 702.40: storm. A trigger goes above the spell `it`; as it resolves, `n` copies of it go on the stack, each with
/// its own priority round and its own counter (a person may choose new targets for each). Then the spell's own round:
/// the spell as it leaves the stack
fn storm_window(g: &mut Game, q: PlayerId, id: u32, n: i32) -> Res<StackItem> {
    let it = item(g, id).expect("the spell is on the stack");
    let (ctr, imp, target) = (it.card.unwrap(), it.imp, it.ctx.counter);
    let r = (|| -> Res {
        if n > 0 {
            let name = format!("{}: storm", g.db.get(ctr).name);
            let trig = new_item(g, q, Some(ctr), Ctx::default(), "ability", imp, StackKind::Trigger, name);
            if !stack_window_item(g, q, trig)?.countered {
                storm_copies(g, q, ctr, target, n, imp)?;
            }
        }
        if !g.trig_queue.is_empty() && g.resolving == 0 {
            flush_triggers(g)?;
        }
        priority(g, id, q)
    })();
    let it = item(g, id).cloned();
    remove_item(g, id);
    r?;
    Ok(it.expect("the spell stays on the stack until its own round is over"))
}

fn storm_copies(g: &mut Game, q: PlayerId, ctr: CardId, target: Option<u32>, n: i32, imp: f64) -> Res {
    let name = g.db.get(ctr).name.to_string();
    let mut ids = vec![];
    for k in 0..n {
        let mut aim = target;
        if crate::human::is_human(g, q) {
            // "you may choose new targets for the copies"
            let others: Vec<&StackItem> = g
                .stack
                .iter()
                .rev()
                .filter(|x| Some(x.id) != target && !x.countered && counter_ok_item(g, q, ctr, x))
                .collect();
            if !others.is_empty() {
                let keep = target.and_then(|t| item(g, t)).map_or("a spell that is gone".into(), |x| x.name.clone());
                let mut labels = vec![format!("keep the target: {keep}")];
                labels.extend(others.iter().map(|x| format!("{}'s {}", g.player(x.controller).name, x.name)));
                let prompt = format!("{name}: target for copy {} of {n}", k + 1);
                let pick = crate::human::choices::choose_one(g, q, "target", &prompt, &labels)?;
                if pick > 0 {
                    aim = Some(others[pick - 1].id);
                }
            }
        }
        let ctx = Ctx { counter: aim, ..Ctx::default() };
        let copy = new_item(g, q, Some(ctr), ctx, "copy", imp, StackKind::Spell, name.clone());
        ids.push(copy.id);
        g.stack_pushes = g.stack_pushes.max(copy.id);
        g.stack.push(copy);
        crate::engine::cast::magecraft(g, q, Some(ctr), true)?;
    }
    for &id in ids.iter().rev() {
        if !on_stack(g, id) {
            continue;
        }
        if !g.trig_queue.is_empty() && g.resolving == 0 {
            flush_triggers(g)?;
        }
        let r = priority(g, id, q);
        let copy = item(g, id).cloned();
        remove_item(g, id);
        r?;
        let Some(copy) = copy.filter(|x| !x.countered && g.player(x.controller).alive) else { continue };
        if let Some(t) = copy.ctx.counter {
            resolve_counter(g, copy.controller, ctr, t)?;
        }
    }
    Ok(())
}

/// counterspell ctr resolves: counter the target if it's still on the stack (unless its controller pays for a soft
/// counter)
pub fn resolve_counter(g: &mut Game, q: PlayerId, ctr: CardId, target: u32) -> Res {
    // a person's Mystic Confluence (practice mode): each counter mode is "unless its controller pays {3}" (so two
    // are {6}), then the other modes they chose
    if &*g.db.get(ctr).name == crate::human::confluence::NAME
        && crate::human::is_human(g, q)
        && let Some((n, bounce, draws)) = g.confluence.take()
    {
        if n > 0 {
            // CR 608.2b: with the spell it was aimed at and every creature gone or illegal, the whole spell does
            // nothing, the draws too
            let spell = item(g, target).is_some_and(|t| !t.countered && target_still_legal(g, q, ctr, None, t));
            let cols = g.db.get(ctr).colors;
            if !spell && !bounce.iter().any(|&m| g.perm(m).on_bf && crate::engine::values::may_target(g, q, cols, m)) {
                crate::glog!(g, "    {} fizzles (every target is gone or illegal)", g.db.get(ctr).name);
                return Ok(());
            }
        }
        // one spell: an unpaid ward on a creature to return counters the counter mode too (CR 702.21a)
        return crate::engine::damage::targeted(g, q, &bounce, |g| {
            if n > 0 {
                resolve_counter_with(g, q, ctr, target, Some(3 * n as i32), None, None)?;
            }
            crate::human::confluence::rest(g, q, &bounce, draws)
        });
    }
    resolve_counter_with(g, q, ctr, target, None, None, None)
}

/// `resolve_counter` for a counterspell with a person's chosen further targets (Mindbreak Trap; None: the AI's rule)
/// and Disrupting Shoal's X
fn resolve_counter_x(
    g: &mut Game,
    q: PlayerId,
    ctr: CardId,
    target: u32,
    chosen: Option<&[u32]>,
    own_x: Option<i32>,
) -> Res {
    if chosen.is_none() && own_x.is_none() {
        return resolve_counter(g, q, ctr, target);
    }
    resolve_counter_with(g, q, ctr, target, None, chosen, own_x)
}

/// `resolve_counter`, with a soft counter's amount given (None: the card's own)
fn resolve_counter_with(
    g: &mut Game,
    q: PlayerId,
    ctr: CardId,
    target: u32,
    soft_n: Option<i32>,
    chosen: Option<&[u32]>,
    own_x: Option<i32>,
) -> Res {
    let t = match item(g, target).cloned() {
        Some(t) if !t.countered => t,
        _ => {
            // the first target is gone (or already countered): the counterspell does nothing, but a Mindbreak Trap
            // with a person's further targets still exiles those that are legal (CR 608.2b: it resolves unless all
            // its targets are illegal)
            if let Some(also) = chosen.filter(|_| &*g.db.get(ctr).name == "Mindbreak Trap") {
                crate::impls::t6_counters::mindbreak_exile_chosen(g, q, also)?;
            }
            return Ok(());
        }
    };
    let (p, c) = (t.controller, t.card.unwrap());
    // "counter target spell if it's blue": a person may aim Pyroblast at any spell
    if &*g.db.get(ctr).name == "Pyroblast" && !g.db.get(c).colors.has('U') {
        crate::glog!(g, "    {} is not blue: Pyroblast does nothing", g.db.get(c).name);
        return Ok(());
    }
    // CR 608.2b: the target is checked again as the counterspell resolves (it may have been changed, or changed
    // itself); an illegal target and the whole spell does nothing
    if !target_still_legal(g, q, ctr, own_x, &t) {
        let sn = g.db.get(c).name.to_string();
        crate::glog!(g, "    {sn} is no longer a legal target: {} does nothing", g.db.get(ctr).name);
        return Ok(());
    }
    if !counterable(g, &t) && !moves_spell(g, ctr) {
        // the spell can't be countered but stays a legal target (CR 101.2): it isn't countered, the rest of the
        // counterspell still happens (Mindbreak Trap exiles)
        let sn = g.db.get(c).name.to_string();
        crate::glog!(g, "    {sn} can't be countered");
        // (the rest of the counterspell still happens: Treasures, a Bird, draws, life, Mana Drain's mana)
        counter_riders(g, q, p, ctr, &t)?;
        if &*g.db.get(ctr).name == "Tibalt's Trickery" {
            crate::impls::t6_counters::tibalt_after(g, q, p, c)?;
        }
        return Ok(());
    }
    let d = g.db.get(ctr);
    let soft = soft_n.unwrap_or_else(|| d.tags.int(Tag::Soft).unwrap_or(0));
    // the AI does not pay one Flusterstorm's {1} when the others aimed at the same spell get it anyway
    let owed = if &*d.name == "Flusterstorm" && !crate::human::is_human(g, p) {
        soft * (1 + aimed_copies(g, ctr, target, 0) as i32)
    } else {
        soft
    };
    // Spell Pierce / Mystic Confluence: pay and it resolves (a person may decline, and is asked whenever their pool and
    // untapped sources can pay: `pay_tax`)
    if soft > 0 && (crate::human::is_human(g, p) || can_pay(g, p, owed as u32, "", false)) {
        let ctr_name = g.db.get(ctr).name.to_string();
        let paid = if crate::human::is_human(g, p) {
            crate::human::choices::pay_tax(g, p, soft as u32, &ctr_name)?
        } else {
            pay(g, p, soft as u32, "", false)?.checked()
        };
        if paid {
            crate::glog!(g, "    {} pays {}", g.player(p).name, soft);
            return Ok(());
        }
    }
    if &*g.db.get(ctr).name == "Perplex" && perplex_discard(g, p, &t)? {
        return Ok(()); // "unless its controller discards their hand"
    }
    // (a spell taken off the stack without being countered is logged as what happens to it)
    let (d, n) = (g.db.get(ctr), g.db.get(c).name.clone());
    let verb = match () {
        _ if &*d.name == "Mindbreak Trap" => format!("exiles {n}"),
        _ if d.tag(Tag::Lapse) && moves_spell(g, ctr) => format!("puts {n} into its owner's library"),
        _ if moves_spell(g, ctr) => format!("returns {n} to its owner's hand"),
        _ => format!("counters {n}"),
    };
    crate::glog!(g, "    {} {verb} with {}", g.player(q).name, g.db.get(ctr).name);
    counter_riders(g, q, p, ctr, &t)?;
    g.player_mut(p).stat("spells_countered", 1);
    g.last_counter = Some(ctr);
    crate::t6stats::counter_hit(g, q, ctr, p);
    if let Some(inner) = t.ctx.counter
        && g.stack.iter().any(|x| x.id == inner && x.controller == q)
    {
        g.player_mut(q).stat("counterwar_won", 1); // q countered the counterspell aimed at q's spell
    }
    let desert = &*g.db.get(ctr).name == "Desertion" && {
        let cd = g.db.get(c);
        !cd.land && (cd.creature || cd.types.has(crate::cards::Types::ARTIFACT))
    };
    if let Some(it) = g.stack.iter_mut().find(|x| x.id == target) {
        it.countered = true;
        it.countered_by = Some(ctr);
        if desert {
            it.ctx.desert_to = Some(q); // Desertion: the countered artifact or creature is q's
        }
    }
    if &*g.db.get(ctr).name == "Mindbreak Trap" {
        // "exile any number of target spells": a person's chosen ones, or (the AI) all the others
        match chosen {
            Some(also) => crate::impls::t6_counters::mindbreak_exile_chosen(g, q, also)?,
            None => crate::impls::t6_counters::mindbreak_exile(g, q)?,
        };
    }
    if &*g.db.get(ctr).name == "Tibalt's Trickery" {
        crate::impls::t6_counters::tibalt_after(g, q, p, c)?; // its controller mills, then casts a card free
    }
    Ok(())
}

/// Is what q's counterspell ctr targets still a legal target for it? The one recheck as it resolves (CR 608.2b): the
/// `ctr` tag's restriction (Disrupting Shoal: a mana value of the X chosen), and for a card without the tag its own
/// restriction or none (never "illegal": Venser returns any spell)
fn target_still_legal(g: &Game, q: PlayerId, ctr: CardId, own_x: Option<i32>, t: &StackItem) -> bool {
    let Some(c) = t.card else { return false };
    if let Some(x) = own_x {
        return crate::engine::cast::stack_mv(g, c, &t.ctx) == x.max(0) as u32;
    }
    let d = g.db.get(ctr);
    if d.tags.str(Tag::Ctr).is_some() {
        return counter_restriction(g, q, ctr, c, Some(t));
    }
    // Not of This World: a spell or ability that targets a permanent q controls
    &*d.name != crate::human::protect::NOTW
        || t.ctx.target.iter().chain(t.ctx.perms.iter()).any(|&m| g.perm(m).on_bf && g.perm(m).owner == q)
}

/// what q's counterspell does besides countering p's spell (stack item t)
fn counter_riders(g: &mut Game, q: PlayerId, p: PlayerId, ctr: CardId, t: &StackItem) -> Res {
    counter_side_effects(g, q, p, ctr)?;
    if &*g.db.get(ctr).name == "Mana Drain"
        && let Some(c) = t.card
    {
        g.player_mut(q).drain_mana += crate::engine::cast::stack_mv(g, c, &t.ctx);
    }
    Ok(())
}

/// Perplex: the controller of the targeted spell (p, stack item t) may discard their hand (an empty one too) to keep it.
/// A person is asked. The AI does it with one card or none, or with three or fewer for a spell that matters a lot.
fn perplex_discard(g: &mut Game, p: PlayerId, t: &StackItem) -> Res<bool> {
    let hand = crate::engine::values::hand_proper(g, p);
    let spell = t.card.map_or_else(String::new, |c| g.db.get(c).name.to_string());
    let discard = if crate::human::is_human(g, p) {
        let prompt = format!("Perplex: discard your hand ({} cards) so {spell} isn't countered?", hand.len());
        crate::human::choices::yes_no(g, p, &prompt)?
    } else {
        hand.len() <= 1 || (t.imp >= 8.0 && hand.len() <= 3)
    };
    if discard {
        crate::glog!(g, "    {} discards their hand: {spell} isn't countered", g.player(p).name);
        if !hand.is_empty() {
            crate::engine::zones::discard_cards(g, p, &hand)?;
        }
    }
    Ok(discard)
}

/// The look-ahead: finish a copied game's stack at once (no more responses), top first, then the triggers waiting
/// to go on it. Python's `settle_stack`.
pub fn settle_stack(g: &mut Game) -> Res {
    while !g.over {
        let Some(it) = g.stack.pop() else { break };
        let p = it.controller;
        if it.countered {
            if it.kind != StackKind::Spell || it.zone == "copy" {
                continue;
            }
            let c = crate::impls::faces::real(g, it.card.unwrap());
            let o = it.ctx.owner.unwrap_or(p); // a card cast from another player's deck goes back to theirs
            let to_gy = crate::engine::cast::countered_to_gy(g, it.zone, &it.ctx, it.countered_by);
            if g.player(o).is_commander(c) {
                if to_gy {
                    crate::engine::zones::gy_arrival(g, o, c, false); // its graveyard trigger, then the command zone
                }
                g.player_mut(o).set_cmd_zone(c, true);
            } else if it.ctx.gy_exile
                || it.countered_by.is_some_and(|x| crate::engine::cast::returns_to_hand(g.db.get(x)))
            {
                // --- gycast: exiled instead of reaching the graveyard, but a counter that sends it to the library or the hand
                // (or exiles it itself) decides first: the same destinations as the live path
                crate::engine::cast::countered_to_zone(g, p, c, &it.zone, &it.ctx, it.countered_by)?;
            } else if it.zone == "gy"
                || it.ctx.exile_after
                || (!to_gy
                    && it.countered_by.is_some_and(|x| g.db.get(x).tag(Tag::Ctrexile) || g.db.get(x).tag(Tag::Fon)))
            {
                g.player_mut(o).exile.push(c);
            } else {
                crate::engine::zones::put_in_gy(g, o, c);
            }
            // what the arrival queued goes on the stack above the spells still under this one: it resolves before them
            // (CR 603.3), so a shuffle that refills the library comes before an underlying draw
            flush_gy_shuffles(g)?;
            continue;
        }
        if it.kind == StackKind::Trigger
            && let Some(t) = &it.ctx.trigger
        {
            call(g, t)?;
            crate::engine::life::check_state(g)?;
            continue;
        }
        if it.kind != StackKind::Spell {
            continue; // an ability: its effect lives with the code that activated it
        }
        let c = it.card.unwrap();
        if let Some(tgt) = it.ctx.counter {
            let own_x = (&*g.db.get(c).name == "Disrupting Shoal").then_some(it.ctx.x);
            let lands = item(g, tgt).is_some_and(|x| {
                x.kind != StackKind::Spell || (target_still_legal(g, p, c, own_x, x) && counterable(g, x))
            });
            if let Some(x) = g.stack.iter_mut().find(|x| x.id == tgt && lands) {
                x.countered = true;
                x.countered_by = Some(c);
            }
            let card = crate::impls::faces::real(g, c); // a face (Spite) goes back to being the card
            if it.zone == "copy" {
            } else if it.ctx.gy_exile || it.zone == "gy" {
                g.player_mut(it.ctx.owner.unwrap_or(p)).exile.push(card); // --- gycast P2c: a counterspell cast from the graveyard
            } else {
                g.player_mut(it.ctx.owner.unwrap_or(p)).gy.push(card);
            }
            continue;
        }
        if g.db.get(c).perm && !it.generic && it.zone == "copy" {
            crate::engine::cast::enter_permanent_copy(g, p, c, &it.ctx)?;
            continue;
        }
        if g.db.get(c).perm && !it.generic {
            (g.entering_spent, g.entering_colored) = (it.ctx.mana_spent, it.ctx.mana_colored);
            let prev = std::mem::replace(&mut g.aim_intent, it.ctx.aim);
            let r = enter(g, p, c, Enter { was_cast: true, finality: it.ctx.finality, ..Enter::default() }); // (--- gycast: Noctis)
            g.aim_intent = prev;
            r?;
            continue;
        }
        crate::engine::cast::resolve(g, p, c, &it.ctx, it.zone)?;
        crate::engine::life::check_state(g)?;
    }
    if !g.trig_queue.is_empty() && !g.over {
        flush_triggers(g)?;
    }
    // a copy made inside the cast of the self-deck line's exile spell carries `exile_intent` for the stack it inherited, which
    // is now settled: the Rust call that would restore it is not in the copy, so the copy's own turn goes on without it
    g.exile_intent = None;
    // the same for the Doomsday line's Gifts Ungiven intent (`impls::doomsday`): a later unrelated Gifts searches normally
    g.gifts_intent = None;
    // and Fblthp's pending-trigger count (`impls::library_out::outlet_live`): a copy made inside the trigger window settles a
    // stack with no Fblthp trigger in it, and the Rust frame that lowers the count is not in the copy
    for pl in &mut g.players {
        pl.lib_win_pending = 0;
    }
    Ok(())
}

/// q countered p's spell with ctr: the counterspell's side effects
pub fn counter_side_effects(g: &mut Game, q: PlayerId, p: PlayerId, ctr: CardId) -> Res {
    let d = g.db.get(ctr);
    let t = d.tags.clone();
    let name = d.name.to_string();
    if t.has(Tag::Offer) {
        add_treasure(g, p, 2)?; // An Offer You Can't Refuse
    }
    if t.has(Tag::Denial) {
        // Arcane Denial (at the next upkeep)
        g.player_mut(p).may_draws += 2;
        g.player_mut(q).delayed_draws += 1;
    }
    if t.has(Tag::Undermine) {
        lose_life(g, p, 3, Some(q), "triggers", Some(false))?; // life loss, not damage
    }
    if t.has(Tag::Swan) {
        // Swan Song gives the caster a 2/2 blue Bird with flying
        let color = Some(crate::cards::Colors::from_letters("U"));
        make_tokens(g, p, Tokens { fly: true, color, types: vec!["bird"], ..Tokens::new(1, 2) })?;
    }
    if name == "Absorb" {
        gain(g, q, 3)?;
    }
    if name == "Ertai Resurrected" {
        // "its controller draws a card" (here, not in Ertai's enters ability, so that the look-ahead counts it)
        crate::glog!(g, "    Ertai Resurrected: {} draws a card", g.player(p).name);
        draw(g, p, 1, false)?;
    }
    if name == "Amazing Acrobatics" && !crate::human::is_human(g, q) {
        crate::impls::bulk_blue::acrobatics_tap(g, q)?; // its other mode: tap one or two creatures
    }
    if name == "Dismiss" || name == "Reprieve" {
        draw(g, q, 1, false)?; // Dismiss: counter target spell. Reprieve: return target spell. Both: draw a card.
    }
    if name == "Statute of Denial"
        && g.player(q).perms.iter().any(|&m| g.is_creature(m) && !g.perm(m).phased && colors_of(g, m).has('U'))
    {
        draw(g, q, 1, false)?; // a blue creature: draw a card, then discard a card
        if crate::human::is_human(g, q) {
            crate::human::choices::discard(g, q, 1, "Discard a card")?;
        } else {
            discard_worst(g, q, 1)?;
        }
    }
    Ok(())
}

/// a counterspell cast and resolved at once, outside the stack (combo interruption, the look-ahead's copies). A
/// counterspell on top of the library (Mystic Forge: `pick_counter` offers it) is a hand card while it is cast and goes
/// back on top if it is not cast after all; a card in neither place is not cast.
pub fn cast_counter(g: &mut Game, q: PlayerId, ctr: CardId, spell: Option<CardId>) -> Res<bool> {
    let from_top = !g.player(q).hand.contains(&ctr);
    if from_top {
        if counter_on_top(g, q) != Some(ctr) {
            // --- gycast P2c: a counterspell cast from the graveyard (exiled instead of reaching it)
            let Some(gp) = gycast::counter_permission(g, q, ctr) else { return Ok(false) };
            start_record(g);
            if !pay_counter_mode(g, q, ctr, spell, gycast::counter_mana_only(&gp), false)? {
                return Ok(false);
            }
            let spent = crate::engine::cast::take_mana_record(g, q);
            pay_counter_extra(g, q, ctr)?;
            let pl = g.player_mut(q);
            let Some(i) = pl.gy.iter().position(|&c| c == ctr) else { return Ok(false) };
            pl.gy.remove(i);
            pl.exile.push(ctr);
            if let gycast::Gyp::Way(w) = &gp {
                gycast::spend(g, &Ctx { gy_once: w.once, ..Ctx::default() });
            }
            g.player_mut(q).spells_this_turn += 1;
            counter_on_cast(g, q, ctr, spent)?;
            let pl = g.player_mut(q);
            pl.stat("counters_cast", 1);
            pl.cast_names.insert(ctr);
            return Ok(true);
        }
        g.player_mut(q).library.pop();
        g.player_mut(q).hand.push(ctr);
    }
    start_record(g);
    let paid = pay_counter(g, q, ctr, spell);
    let spent = if matches!(paid, Ok(true)) { crate::engine::cast::take_mana_record(g, q) } else { (0, false) };
    if !matches!(paid, Ok(true)) {
        if from_top && let Some(i) = g.player(q).hand.iter().position(|&x| x == ctr) {
            g.player_mut(q).hand.remove(i);
            g.player_mut(q).library.push(ctr);
        }
        return paid;
    }
    pay_counter_extra(g, q, ctr)?;
    let pl = g.player_mut(q);
    let Some(i) = pl.hand.iter().position(|&c| c == ctr) else { return Ok(false) };
    pl.hand.remove(i);
    if g.db.get(ctr).creature {
        // Mystic Snake / Venser: the counter is a creature
        let n = &*g.db.get(ctr).name;
        g.skip_etb = n == "Venser, Shaper Savant" || ETB_COUNTERS.contains(&n);
        (g.entering_spent, g.entering_colored) = spent;
        let r = enter(g, q, ctr, Enter { was_cast: true, ..Enter::default() });
        g.skip_etb = false;
        r?;
    } else {
        g.player_mut(q).gy.push(ctr);
    }
    g.player_mut(q).spells_this_turn += 1;
    counter_on_cast(g, q, ctr, spent)?;
    g.trig_queue.retain(|t| !matches!(t.act, TrigAct::CastCounter { .. })); // the caller does the countering
    let pl = g.player_mut(q);
    pl.stat("counters_cast", 1);
    pl.cast_names.insert(ctr);
    Ok(true)
}

/// the additional cost of a counterspell that is not part of its price (Deprive's land), for a cast that does not go
/// through `counter_cast`
fn pay_counter_extra(g: &mut Game, q: PlayerId, ctr: CardId) -> Res {
    if crate::engine::cast::sac_or_pay(g, ctr).is_none() && crate::engine::cast::has_extra_cost(g, ctr) {
        crate::engine::cast::pay_extra_cost(g, q, ctr, &mut Ctx::default())?;
    }
    Ok(())
}

/// Priority in a step of the turn, to each player in turn order from the active player. The AI acts here when it's
/// attacked (instant removal on an attacker); its other instant-speed plays keep their own timing. Python's
/// `step_priority`.
pub fn step_priority(g: &mut Game, step: &str, defender: Option<PlayerId>, attackers: &[PermId]) -> Res {
    let Some(a) = g.active else { return Ok(()) };
    if g.over {
        return Ok(());
    }
    let order: Vec<PlayerId> = std::iter::once(a).chain(g.after(a)).collect();
    for q in order {
        if !g.player(q).alive || g.over {
            continue;
        }
        if crate::human::is_human(g, q) {
            // (priority in an upkeep, combat or end step: never a time to cast a sorcery, `Game::priority_of`)
            let prev = g.priority_of.replace(q);
            let r = crate::human::human::step_priority(g, q, step, defender, attackers);
            g.priority_of = prev;
            r?;
        } else if step == "attackers" && Some(q) == defender {
            ai::attack_response(g, q, a, attackers)?;
        } else if step == "combat" && q != a {
            // --- generic-paths: tap the attacker q fears (Errant Doomsayers, Whipcorder), any deck
            crate::impls::galadriel::precombat(g, q)?;
        }
        if step == "combat" && q != a && !g.hooks.is_empty() && !crate::human::is_human(g, q) {
            crate::cardcode::opposition_precombat(g, q)?; // Opposition: tap the attackers down
        }
    }
    Ok(())
}
