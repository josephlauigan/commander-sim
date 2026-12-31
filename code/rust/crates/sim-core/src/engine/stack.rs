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
use crate::engine::cast::{castable, on_cast};
use crate::engine::choice::{AiPick, Spec, TrigChoice};
use crate::engine::gycast;
use crate::engine::hooks::run_hook;
use crate::engine::life::{check_state, gain, lose_life};
use crate::engine::mana::{can_pay, pay};
use crate::engine::values::{colors_of, commander_out, has_type, pval};
use crate::engine::zones::{Enter, Tokens, add_treasure, draw, enter, make_tokens};
use crate::flow::{Probe, Res, Stop};
use crate::hooks::{TrigAct, Trigger};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::gy_casters;
use crate::satsum::SatSum;
use crate::state::{Ctx, DataKey, Game, StackItem, StackKind, Val};
use crate::sym::Sym;
use crate::tag::Tag;

// ------------------------------------------------------------------ the trigger queue
/// triggered abilities that just triggered: on the stack now, or once the spell resolving has finished
pub fn queue_triggers(g: &mut Game, entries: Vec<Trigger>) -> Res {
    if entries.is_empty() {
        return Ok(());
    }
    queue_triggers_no_flush(g, entries);
    if g.resolving == 0 { flush_triggers(g) } else { Ok(()) }
}

/// `queue_triggers` without the flush: for a mover that moves several things first (a mill of ten) and flushes at its
/// end (`flush_if_idle`, or `flush_gy_shuffles` for a graveyard shuffle).
pub fn queue_triggers_no_flush(g: &mut Game, mut entries: Vec<Trigger>) {
    if entries.is_empty() {
        return;
    }
    for t in &mut entries {
        t.cast_etb = g.last_cast_etb;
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
    // the trigger's permanent is the source of the damage it deals; what that damage triggers waits for the loop that
    // resolves this trigger (CR 603.3)
    let r = crate::impls::noncombat_damage::resolving(g, t.src, |g| match &t.act {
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
    });
    g.last_cast_etb = prev;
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
    let prev = std::mem::replace(&mut g.trig_probe, true);
    let prev_wins = std::mem::take(&mut g.probe_wins);
    let prev_chooses = std::mem::replace(&mut g.probe_chooses, false);
    // a probe must not flush a nested batch: whatever it fires is held (and removed again below)
    g.resolving += 1;
    let mut r = call(g, t);
    g.resolving -= 1;
    g.trig_probe = prev;
    g.last_cast_etb = prev_ce;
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
        TrigAct::CombatCards { .. } => "CombatDamageCards".into(),
        TrigAct::JaxisDraw { .. } => "JaxisDraw".into(),
        TrigAct::RivazExile { .. } => "RivazExile".into(),
        TrigAct::WarpExile { .. } => "WarpExile".into(),
        TrigAct::EtbOnce { .. } => "EtbOnce".into(),
        TrigAct::Dsl { .. } => "Dsl".into(),
        TrigAct::Scourge { .. } => "Scourge".into(),
        TrigAct::Madness { .. } => "Madness".into(),
        TrigAct::GyShuffle { .. } => "GyShuffle".into(),
    }
}

/// `"<source> [<kind>]"`: how the audit lists name a trigger
fn audit_label(g: &Game, t: &Trigger) -> String {
    let name = match (&t.act, t.src) {
        (TrigAct::Madness { c, .. } | TrigAct::GyShuffle { c, .. }, _) => g.db.get(*c).name.to_string(),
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
            TrigAct::Madness { c, .. } | TrigAct::GyShuffle { c, .. } => g.db.get(*c).name.to_string(),
            _ => src_name(g, t.src),
        };
        let mut name = format!("{from}: {}", t.name.unwrap_or("trigger"));
        // --- card-models-2: a compiled trigger with a single target is aimed as it goes on the stack
        let (target, dsl_ab) = match &t.act {
            TrigAct::Dsl { p, src, card, idx, ctx } if ctx.target.is_none() => {
                (crate::dsl::aim(g, *p, *card, *idx, Some(*src)), Some((*card, *idx)))
            }
            TrigAct::Dsl { card, idx, .. } => (None, Some((*card, *idx))),
            _ => (None, None),
        };
        // a hook's choice shows on the item: the first permanent and player it targets, and the names, for a responder
        let (target, face) = match t.choice.as_deref() {
            Some(c) => {
                if c.had_targets {
                    name = format!("{name} -> {}", c.describe(g, t.controller));
                }
                (target.or(c.first_perm()), c.first_player())
            }
            None => (target, None),
        };
        g.stack.push(StackItem {
            id,
            controller: t.controller,
            card,
            ctx: Ctx { source: t.src, trigger: Some(Box::new(t.clone())), target, face, dsl_ab, ..Ctx::default() },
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
            let mut t = t;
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
            let Some(ch) = spec.choose(g, p, ai, &who)? else { return Ok(None) };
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
            match spec.choose(g, p, ai, &who)? {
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
    StackItem {
        id,
        controller: p,
        card,
        ctx,
        zone,
        imp,
        aff: vec![],
        generic: false,
        kind,
        name,
        passed: vec![],
        countered: false,
        countered_by: None,
    }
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
    // p's own copier: Peter Parker's Camera can copy its trigger
    if p.is_some_and(|p| camera_ready(g, p) || crate::impls::t12_brago_meren::resonator_ready(g, p)) {
        return true;
    }
    g.players.iter().filter(|q| Some(q.id) != p && q.alive).any(|q| {
        q.hand.iter().any(|&c| {
            let n = &*g.db.get(c).name;
            ABILITY_ANSWERS.contains(&n) || ABILITY_ANSWERS_HAND.contains(&n)
        }) || q
            .perms
            .iter()
            .any(|&m| !g.perm(m).phased && g.perm(m).cd.is_some_and(|c| ABILITY_ANSWERS.contains(&&*g.db.get(c).name)))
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
    target: Option<PermId>,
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
    let it =
        new_item(g, p, card, Ctx { source: src, target, ..Ctx::default() }, "ability", imp, StackKind::Ability, full);
    stack_window(g, p, it)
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
        return Ok(AbilityRes { resolves: false, target, copies: 0 });
    }
    if g.over || !abilities_answered(g, Some(p)) {
        return Ok(AbilityRes { resolves: true, target, copies: 0 });
    }
    let imp = imp.unwrap_or_else(|| 3.0 + src.filter(|&m| g.perm(m).on_bf).map_or(0.0, |m| 0.5 * pval(g, m)));
    let card = src.and_then(|m| g.perm(m).cd);
    let full = format!("{}: {name}", src_name(g, src));
    let ctx = Ctx { source: src, ..ctx };
    let it = new_item(g, p, card, ctx, "ability", imp, StackKind::Ability, full);
    let out = window_item(g, p, it, crate::human::is_human(g, p))?; // the person's Rings of Brighthearth may copy it
    let copies = ability_copies(g, &out);
    Ok(AbilityRes { resolves: !out.countered, target: out.ctx.target, copies })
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
    target: Option<PermId>,
) -> Res<bool> {
    crate::t6stats::flow_source(g, p, Some(cd)); // --- ai-flow
    if g.over || !abilities_answered(g, Some(p)) {
        return Ok(true);
    }
    let full = format!("{}: {name}", g.db.get(cd).name);
    let ctx = Ctx { target, ..Ctx::default() };
    let it = new_item(g, p, Some(cd), ctx, "ability", imp.unwrap_or(3.0), StackKind::Ability, full);
    stack_window(g, p, it)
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

/// the Rings of Brighthearth p (a person) controls: on the battlefield, not phased out
pub fn rings_of(g: &Game, p: PlayerId) -> Vec<PermId> {
    if !crate::human::is_human(g, p) {
        return vec![];
    }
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
        let prompt = match RINGS_AUTO.with(|c| c.get()) {
            Some(false) => continue,
            Some(true) => None,
            None => Some(format!("Rings of Brighthearth: pay {{2}} to copy {}?", it.name)),
        };
        if !crate::human::mana::pay_tax_ask(g, p, 2, "Rings of Brighthearth", prompt)? {
            continue;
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

/// `ability_window` for an ability of the person's whose caller carries out its copies (Rings of Brighthearth): the
/// result is whether it resolves, and how many copies resolved before it. Anyone else gets `ability_window` as is.
pub fn ability_window_rc(
    g: &mut Game,
    p: PlayerId,
    src: Option<PermId>,
    name: &str,
    imp: Option<f64>,
    target: Option<PermId>,
) -> Res<(bool, usize)> {
    if !crate::human::is_human(g, p) {
        return Ok((ability_window(g, p, src, name, imp, target)?, 0));
    }
    let flow = src.and_then(|m| g.perm(m).cd);
    crate::t6stats::flow_source(g, p, flow);
    if let Some(m) = src
        && crate::impls::combos::normal_play_window(g, p, m)?
    {
        return Ok((false, 0));
    }
    if g.over {
        return Ok((true, 0));
    }
    let imp = imp.unwrap_or_else(|| 3.0 + src.filter(|&m| g.perm(m).on_bf).map_or(0.0, |m| 0.5 * pval(g, m)));
    let card = src.and_then(|m| g.perm(m).cd);
    let full = format!("{}: {name}", src_name(g, src));
    let it =
        new_item(g, p, card, Ctx { source: src, target, ..Ctx::default() }, "ability", imp, StackKind::Ability, full);
    let out = window_item(g, p, it, true)?;
    Ok((!out.countered, ability_copies(g, &out)))
}

/// `ability_window_card` for the person's ability whose source is a card (see `ability_window_rc`)
pub fn ability_window_card_rc(
    g: &mut Game,
    p: PlayerId,
    cd: CardId,
    name: &str,
    imp: Option<f64>,
    target: Option<PermId>,
) -> Res<(bool, usize)> {
    if !crate::human::is_human(g, p) {
        return Ok((ability_window_card(g, p, cd, name, imp, target)?, 0));
    }
    crate::t6stats::flow_source(g, p, Some(cd));
    if g.over {
        return Ok((true, 0));
    }
    let full = format!("{}: {name}", g.db.get(cd).name);
    let ctx = Ctx { target, ..Ctx::default() };
    let it = new_item(g, p, Some(cd), ctx, "ability", imp.unwrap_or(3.0), StackKind::Ability, full);
    let out = window_item(g, p, it, true)?;
    Ok((!out.countered, ability_copies(g, &out)))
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
    target: Option<PermId>,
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
        return Ok(AbilityRes { resolves: true, target, copies: 0 });
    }
    let full = format!("{}: {name}", g.db.get(cd).name);
    let it = new_item(g, p, Some(cd), ctx, "ability", imp.unwrap_or(3.0), StackKind::Ability, full);
    let out = window_item(g, p, it, crate::human::is_human(g, p))?;
    let copies = ability_copies(g, &out);
    Ok(AbilityRes { resolves: !out.countered, target: out.ctx.target, copies })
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
    target: Option<PermId>,
    worth: f64,
    mut eff: impl FnMut(&mut Game, bool) -> Res,
) -> Res<bool> {
    let ctx = Ctx { target, copy_worth: Some(worth), ..Ctx::default() };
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
        eff(g, false)?;
        crate::impls::kr_weaponry::boundary(g)?;
    }
    Ok(r.resolves)
}

/// pay equip {n} for equipment e onto m; it attaches if the ability resolves and both are still there
pub fn equip_to(g: &mut Game, p: PlayerId, e: PermId, m: PermId, n: u32) -> Res<bool> {
    if !pay(g, p, n, "", false)? {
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
    ability_run_w(g, p, Some(e), None, &name, None, Some(m), 0.0, |g, is_copy| {
        let mut t = m;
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
        if g.perm(t).on_bf && g.perm(e).on_bf {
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
    remove_item(g, id);
    r?;
    Ok(!countered)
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
    if !g.player(q).alive
        || g.over
        || crate::engine::values::silenced(g, q)
        || (g.locks_used && crate::engine::cast::split_second_up(g))
        || g.plan_for.is_some_and(|x| x != q)
    // --- ai-planner: a planner's copy: only its player acts
    {
        return Ok(false);
    }
    let n = g.stack_pushes;
    crate::impls::noncombat_damage::outside(g, |g| {
        if crate::human::is_human(g, q) { crate::human::human::stack_priority(g, q) } else { ai_respond(g, q) }
    })?;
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
    if g.db.get(c).tag(Tag::Unc)
        || crate::engine::hooks::any_uncounterable(g, p, c)
        || mistrised(g, c)
        || crate::engine::values::veil_shield(g, p)
    {
        return Ok((true, None));
    }
    let name = g.db.get(c).name.to_string();
    let mut it = new_item(g, p, Some(c), Ctx::default(), "hand", imp, StackKind::Spell, name);
    it.aff = aff;
    // remember who countered it (Python's LAST_COUNTER)
    let ok = stack_window_keep(g, p, it)?;
    if !ok.0 {
        g.last_counter = ok.1;
    }
    Ok(ok)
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
/// round of priority (an activated ability of theirs: `ability_window_ex`, `ability_window_rc`)
fn window_item(g: &mut Game, p: PlayerId, new: StackItem, rings: bool) -> Res<StackItem> {
    let id = new.id;
    g.stack_pushes = g.stack_pushes.max(id);
    g.stack.push(new);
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

/// `counterable` without Veil of Summer: Mindbreak Trap exiles a spell, it does not counter it (Veil does not stop it)
pub fn counterable_but_veil(g: &Game, it: &StackItem) -> bool {
    let Some(c) = it.card else { return true };
    !(g.db.get(c).tag(Tag::Unc) || crate::engine::hooks::any_uncounterable(g, it.controller, c) || mistrised(g, c))
}

/// does ctr return the spell instead of countering it (Reprieve, a remand)? It takes one that can't be countered too
pub fn returns_spell(g: &Game, ctr: CardId) -> bool {
    g.db.get(ctr).tag(Tag::Remand)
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
    if top.kind != StackKind::Spell {
        // an ability (or trigger): Azorius Guildmage, Tishana's Tidebinder
        // --- card-models-2: an ability aimed at q's permanent: Redirect Lightning turns it on its controller's own
        if top.ctx.target.is_some_and(|t| g.perm(t).owner == q)
            && crate::impls::t6_redirects::redirect_ability(g, q, top_id)?
        {
            return Ok(());
        }
        if top.imp >= 6.0 {
            crate::cardcode::answer_ability(g, q, top_id)?;
        }
        return Ok(());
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
    if top.ctx.counter.is_some() && crate::cardcode::veil_respond(g, q, top_id)? {
        return Ok(());
    }
    // --- card-models-2: a counterspell aimed at q's important spell: Redirect Lightning turns it on another spell
    if top.ctx.counter.is_some() && crate::impls::t6_redirects::redirect_counter(g, q, top_id)? {
        return Ok(());
    }
    if counter_on_top(g, q).is_none()
        && !hand.iter().any(|&x| g.db.get(x).tag(Tag::Ctr) || &*g.db.get(x).name == "Venser, Shaper Savant")
        && gycast::gy_counters(g, q).is_empty() // --- gycast P2c: a counterspell the graveyard lets q cast
        && gy_casters::strip_counter(g, q).is_none()
    // ... or one a Bösium Strip would
    {
        return Ok(()); // nothing to respond with
    }
    // a spell that can't be countered (Veil of Summer, Cavern of Souls, Shepherd, an uncounterable card): only
    // Mindbreak Trap answers it (it exiles; it does not counter)
    let veiled = !counterable(g, &top) && trap_exilable(g, &top) && top.ctx.counter.is_none();
    if !counterable(g, &top) && !veiled {
        return Ok(());
    }
    let c = top.card.unwrap();
    if let Some(target) = top.ctx.counter {
        // a counterspell: answer it only to save your own spell
        let Some(t) = item(g, target) else { return Ok(()) };
        if t.controller != q || t.imp < 6.0 {
            return Ok(());
        }
        answer_with_counter(g, q, c, None, top_id)?;
        return Ok(());
    }
    let imp = imp_seen_by(g, q, &top);
    let val = value_seen_by(g, q, &top);
    if val <= 0.0 && top.aff.is_empty() {
        return Ok(());
    }
    let nc = hand.iter().filter(|&&x| g.db.get(x).tag(Tag::Ctr)).count()
        + usize::from(counter_on_top(g, q).is_some())
        + gycast::gy_counters(g, q).len()
        + usize::from(gy_casters::strip_counter(g, q).is_some());
    let mut thr = ai_counter_threshold(g, q);
    if nc == 0 {
        return Ok(());
    }
    let only = veiled.then_some("Mindbreak Trap");
    let pk = item(g, top_id).and_then(|it| pick_counter_at(g, q, it, only));
    if only.is_some() && pk.is_none() {
        return Ok(());
    }
    if let Some(pk) = pk {
        // Force of Will pitched (no mana for it): two cards for one
        let (cg, cp) = counter_cost(g, pk, Some(c), Some(q));
        if g.db.get(pk).tag(Tag::Free) && !crate::engine::mana::can_pay_price(g, q, pk, cg, &cp, false) {
            thr += 1.5;
        } else if altcost::use_alt(g, q, pk, Some(c), cg, &cp) {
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
    let pick = |g: &Game, only: Option<&str>| item(g, top_id).and_then(|it| pick_counter_at(g, q, it, only));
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
        let (cg, cp) = counter_cost(g, ctr, Some(c), Some(q));
        can_pay(g, q, cg + 3, &cp, false)
            || (counter_alt_label(g, q, ctr, Some(c)).is_some()
                && can_pay(g, q, 3 + altcost::tax(g, q, ctr), "", false))
    });
    if pays && gycast::with_now(g, q, ctr, None, |g| pick(g, Some(&name))) == Some(ctr) {
        // the Strip's {3} must leave the sources the counterspell's own mana needs (the planner pays a generic cost from the most
        // plentiful colour, which can be the blue sources of a mixed base): they are held back while it is paid
        let held = counter_lands(g, q, ctr, c);
        for &l in &held {
            g.perm_mut(l).tapped = true;
        }
        let spare = !held.is_empty() && can_pay(g, q, 3, "", false);
        if !spare {
            for &l in &held {
                g.perm_mut(l).tapped = false; // not enough besides them: pay as before
            }
        }
        let activated = gy_casters::strip_activate(g, m, q);
        if spare {
            for &l in &held {
                g.perm_mut(l).tapped = false;
            }
        }
        if activated? && let Some(ctr) = pick(g, None) {
            cast_counter_spell(g, q, ctr, top_id)?;
        }
    }
    Ok(())
}

/// --- gycast P2c: the untapped lands the mana cost of counterspell ctr (at spell c, priced as if cast from the graveyard) would
/// tap by itself; none when that mana can't be paid after the Strip's {3} (the counterspell is then paid by an alternative cost)
fn counter_lands(g: &mut Game, q: PlayerId, ctr: CardId, c: CardId) -> Vec<PermId> {
    use crate::engine::mana::{self, Source};
    let (cg, cp) = gycast::with_now(g, q, ctr, None, |g| counter_cost(g, ctr, Some(c), Some(q)));
    if !can_pay(g, q, cg + 3, &cp, false) {
        return vec![];
    }
    let prev = g.pay_for.replace(ctr);
    let u = mana::mana_units(g, q, false);
    let plan = mana::plan_pay(g, &u, cg, &cp);
    g.pay_for = prev;
    let Some((used, _)) = plan else { return vec![] };
    u.iter()
        .zip(used)
        .filter(|(_, n)| *n > 0)
        .filter_map(|(w, _)| if let Source::Land(l) = w.src { Some(l) } else { None })
        .collect()
}

/// The importance of `it` as responder q reads it. A Tier 6 caster's Ad Nauseam is a win spell (8) to the Tier 6
/// table only. A counterer of any other tier judges it by the generic rules, as it would anyone's (JD, 2026-11-01).
/// Every other item: its own `imp`.
pub fn imp_seen_by(g: &Game, q: PlayerId, it: &StackItem) -> f64 {
    match it.card {
        Some(c)
            if it.kind == StackKind::Spell
                && !crate::impls::t6_plans::is_t6(g, q)
                && ai::pool::t6_win_spell(g, it.controller, c) =>
        {
            ai::combo_imp(g, it.controller, c).max(ai::pool::spell_importance_generic(g, it.controller, c))
        }
        _ => it.imp,
    }
}

/// `StackItem::value_to(q)` with q's reading of the importance (`imp_seen_by`)
pub fn value_seen_by(g: &Game, q: PlayerId, it: &StackItem) -> f64 {
    it.aff.iter().find(|x| x.0 == q).map_or_else(|| imp_seen_by(g, q, it), |x| x.1)
}

// ------------------------------------------------------------------ counterspells
/// can counterspell ctr counter spell c: its `ctr` tag's restriction, and the kind of spell its text names beyond that
/// (`counter_text_ok`). Whose spell it is and what it targets are `counter_aim_ok`'s
pub fn counter_ok(g: &Game, ctr: CardId, c: CardId) -> bool {
    counter_text_ok(g, ctr, c) && counter_tag_ok(g, ctr, c)
}

/// the kinds of spell a counterspell's text names that the `ctr` tag does not say, read from the card's text
/// (`tests/fix_vivi6.rs` lists every `ctr` card whose text limits what it takes and how each is held to it)
fn counter_text_ok(g: &Game, ctr: CardId, c: CardId) -> bool {
    let d = g.db.get(c);
    match &*g.db.get(ctr).name {
        "Dispel" => d.instant,
        "Flusterstorm" => d.instant || d.sorcery,
        "Warping Wail" => d.sorcery,
        "Precise Redaction" => d.colors.has('W') || d.colors.has('B'),
        _ => true,
    }
}

/// may q's counterspell ctr target this spell, as to whose it is, what it targets and its mana value against q's board
/// (CR 115.1)? The kind of spell is `counter_ok`'s
pub fn counter_aim_ok(g: &Game, q: PlayerId, ctr: CardId, it: &StackItem) -> bool {
    match &*g.db.get(ctr).name {
        // "target spell ... an opponent controls"
        "Sink into Stupor // Soporific Springs" | "Hope-Ender Coatl" => it.controller != q,
        // "target spell that targets a permanent you control"
        "Rebuff the Wicked" => {
            it.ctx.target.iter().chain(&it.ctx.perms).any(|&m| g.perm(m).on_bf && g.perm(m).owner == q)
        }
        // "mana value X or less, where X is the number of Faeries you control" (the Sprite itself is one as it asks)
        "Spellstutter Sprite" => {
            let faeries = g.player(q).perms.iter().filter(|&&m| has_type(g, m, "faerie") && !g.perm(m).phased).count();
            it.card.is_some_and(|s| g.db.get(s).cmc as usize <= faeries + 1)
        }
        _ => true,
    }
}

/// the topmost spell on the stack with card c. Two items may share a card (a copy, two players' decks): code that has
/// chosen a spell asks about that item (`pick_counter_at`, `legal::check_counter_at`), not about its card
pub fn topmost(g: &Game, c: CardId) -> Option<&StackItem> {
    g.stack.iter().rev().find(|x| x.kind == StackKind::Spell && x.card == Some(c))
}

/// `counter_aim_ok` for the topmost spell with card c; true when no such spell is there
pub fn counter_aim_card(g: &Game, q: PlayerId, ctr: CardId, c: CardId) -> bool {
    topmost(g, c).is_none_or(|it| counter_aim_ok(g, q, ctr, it))
}

fn counter_tag_ok(g: &Game, ctr: CardId, c: CardId) -> bool {
    let d = g.db.get(c);
    match g.db.get(ctr).tags.str(Tag::Ctr) {
        Some("any") => true,
        Some("nc") => !d.creature,
        // (an enchantment creature spell is an enchantment spell too: Swan Song)
        Some("ise") => d.instant || d.sorcery || d.types.has(crate::cards::Types::ENCHANTMENT),
        Some("is") => d.instant || d.sorcery, // Muddle the Mixture
        Some("mv4") => d.cmc >= 4,
        Some("cre") => d.creature,
        Some("mv1") => d.cmc == 1,                                // Mental Misstep
        Some("cre2") => d.creature && (d.pow <= 2 || d.tgh <= 2), // Stern Scolding
        Some("blue") => d.colors.has('U'),                        // Pyroblast / Red Elemental Blast
        Some("crleg") => d.creature || d.tag(Tag::Leg),           // Icy Reception: creature or legendary spell
        // Disrupting Shoal counters a spell only if its mana value is X. The AI always chooses X equal to the spell's
        // mana value (`counter_cost`; the pitch needs a blue card of that value, `t6_counters::shoal_pitch`).
        Some("mvx") => true,
        _ => false,
    }
}

/// (generic, pips) a counterspell costs against this spell (Brush Off: {1}{U} against an instant or sorcery;
/// Wizard's Retort: {1} less while q controls a Wizard)
pub fn counter_cost(g: &Game, ctr: CardId, spell: Option<CardId>, q: Option<PlayerId>) -> (u32, String) {
    let (gn, pips) = counter_cost_base(g, ctr, spell, q);
    // Every counter's chosen base cost uses the same taxes, reductions, mana minimum and symbol choices.
    match q {
        Some(q) => crate::human::legal::quoted(g, q, ctr, |g| crate::engine::mana::cost_of_alt(g, q, ctr, gn, &pips)),
        None => (gn, pips),
    }
}

/// The price ctr's caster pays for it: `counter_cost`, but the AI takes Mental Misstep's 2 life over its {U} when it can
/// pay either (its life floor, a locked total, taxes and Trinisphere as for any price).
fn counter_price(g: &Game, ctr: CardId, spell: Option<CardId>, q: PlayerId) -> (u32, String) {
    if g.db.get(ctr).tags.has(Tag::Misstep) && !crate::human::is_human(g, q) {
        let (gn, pips) = counter_cost_base(g, ctr, spell, Some(q));
        return crate::engine::mana::cost_of_alt_by_life(g, q, ctr, gn, &pips);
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
        return (g.db.get(s).cmc, d.pips.to_string()); // {X}{U}{U}, X = the spell's mana value
    }
    if &*d.name == "Louisoix's Sacrifice" {
        return (d.generic + 2, d.pips.to_string()); // the additional cost: pay {2} (or sacrifice a legendary creature)
    }
    if &*d.name == "Phantom Interference" {
        return (1, "U".into()); // spree: the counter mode costs {1} more (the Spirit mode: bulk_blue::spree_extra)
    }
    if &*d.name == "Wizard's Retort"
        && let Some(q) = q
        && g.player(q).perms.iter().any(|&m| g.is_creature(m) && !g.perm(m).phased && has_type(g, m, "wizard"))
    {
        return (d.generic.saturating_sub(1), d.pips.to_string());
    }
    (d.generic, d.pips.to_string())
}

/// a blue card, for "exile a blue card from your hand" (Force of Will, Force of Negation, Snapback ...): a {U} in its
/// cost, a Phyrexian {U/P} (Gitaxian Probe, whose cost has no plain {U}), or blue among its colours (hybrid)
pub fn blue_card(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    d.pips.contains('U') || d.phyrexian.contains('U') || d.colors.has('U')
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
    let blue = g.player(q).lands.iter().filter(|&&l| crate::engine::mana::land_colors_now(g, q, l).has('U')).count();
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
        let t = &d.tags;
        if !crate::ai::rules::followup_ok(g, q, ctr) {
            continue; // --- phase4-rules: a Pact whose upkeep (with every debt owed) can't be paid
        }
        if &*d.name == "Venser, Shaper Savant"
            && g.settings.counter_threshold(g.player(q).key).is_none()
            && !t.has(Tag::Ctr)
        {
            let (cg, cp) = counter_cost(g, ctr, Some(c), Some(q));
            if crate::engine::mana::can_pay_price(g, q, ctr, cg, &cp, false)
                && castable(g, q, ctr, zone)
                && cheaper(best, ctr)
            {
                best = Some(ctr);
            }
            continue;
        }
        if !t.has(Tag::Ctr) || !counter_ok(g, ctr, c) || it.is_some_and(|it| !counter_aim_ok(g, q, ctr, it)) {
            continue;
        }
        if g.cast_checks() && !castable(g, q, ctr, zone) {
            continue;
        }
        // the free modes pay the cost increases (Defense Grid) in mana: `altcost::tax`, 0 when nothing taxes spells
        let taxed_ok = altcost::tax_payable(g, q, ctr);
        if gp.is_some_and(gycast::counter_mana_only) {
            // a flashback mark: the mana cost only, no alternative cost
            let (cg, cp) = counter_cost(g, ctr, Some(c), Some(q));
            if crate::engine::mana::can_pay_price(g, q, ctr, cg, &cp, false) && (cheaper(best, ctr) || loose) {
                best = Some(ctr);
                loose = false;
            }
            continue;
        }
        if t.has(Tag::Fierce) && commander_out(g, q) && taxed_ok {
            return Some(ctr); // Fierce Guardianship: free with your commander out
        }
        if t.has(Tag::Pact) && pact_affordable(g, q) && taxed_ok {
            return Some(ctr); // Pact of Negation: free now, {3}{U}{U} next upkeep
        }
        if t.has(Tag::Pact) && crate::impls::t6_plans::is_t6(g, q) {
            continue; // Tier 6: a Pact whose upkeep can't be paid is not cast (the {0} cost fell through to `can_pay` below)
        }
        if t.has(Tag::Misstep) {
            let (cg, cp) = counter_price(g, ctr, Some(c), q);
            if crate::engine::mana::price_life(g, q, ctr, &cp) > 0
                && crate::engine::mana::can_pay_price(g, q, ctr, cg, &cp, false)
            {
                return Some(ctr); // Mental Misstep: its mana paid with 2 life
            }
        }
        if t.has(Tag::Fon) && g.active != Some(q) && !blue_in_hand(g, q, ctr).is_empty() && taxed_ok {
            return Some(ctr); // Force of Negation: free on others' turns
        }
        let (cg, cp) = counter_cost(g, ctr, Some(c), Some(q));
        if t.has(Tag::Free) {
            // the alternative cost takes 1 life
            let pitch = !blue_in_hand(g, q, ctr).is_empty() && may_pay_life(g, q, 1);
            if (pitch && taxed_ok || crate::engine::mana::can_pay_price(g, q, ctr, cg, &cp, false)) && best.is_none() {
                best = Some(ctr);
                loose = true;
            }
            continue;
        }
        if altcost::use_alt(g, q, ctr, Some(c), cg, &cp) {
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
        if crate::engine::mana::can_pay_price(g, q, ctr, cg, &cp, false) && (cheaper(best, ctr) || loose) {
            best = Some(ctr);
            loose = false;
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

/// the alternative cost a person may pay for counterspell ctr instead of its mana now, as a label (None: none)
pub fn counter_alt_label(g: &Game, q: PlayerId, ctr: CardId, spell: Option<CardId>) -> Option<String> {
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
    if altcost::slot(g, ctr).is_some() && altcost::available(g, q, ctr, spell) {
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
        return altcost::pay_tax(g, q, ctr);
    }
    if t.has(Tag::Pact) {
        if !altcost::pay_tax(g, q, ctr)? {
            return Ok(false);
        }
        g.player_mut(q).pacts += 1;
        return Ok(true);
    }
    if t.has(Tag::Misstep) && crate::engine::mana::can_pay_life(g, q, 2) {
        if !altcost::pay_tax(g, q, ctr)? {
            return Ok(false);
        }
        lose_life(g, q, 2, Some(q), "other", None)?;
        return Ok(true);
    }
    if t.has(Tag::Fon) && g.active != Some(q) {
        return Ok(altcost::pay_tax(g, q, ctr)? && pitch(g)?);
    }
    if t.has(Tag::Free) {
        if !(crate::engine::mana::can_pay_life(g, q, 1) && altcost::pay_tax(g, q, ctr)? && pitch(g)?) {
            return Ok(false);
        }
        lose_life(g, q, 1, Some(q), "other", None)?;
        return Ok(true);
    }
    if altcost::slot(g, ctr).is_some() {
        return altcost::pay_alt(g, q, ctr, spell);
    }
    Ok(false)
}

/// pay counterspell ctr's cost (or its alternative cost) against spell; true if paid
pub fn pay_counter(g: &mut Game, q: PlayerId, ctr: CardId, spell: Option<CardId>) -> Res<bool> {
    pay_counter_mode(g, q, ctr, spell, false)
}

/// `pay_counter`; `mana_only`: the card's mana cost and no alternative cost (a counterspell cast from the graveyard with the
/// flashback a mark gave it)
pub fn pay_counter_mode(g: &mut Game, q: PlayerId, ctr: CardId, spell: Option<CardId>, mana_only: bool) -> Res<bool> {
    let prev = g.pay_for.replace(ctr);
    let result = pay_counter_inner(g, q, ctr, spell, mana_only);
    g.pay_for = prev;
    result
}

fn pay_counter_inner(g: &mut Game, q: PlayerId, ctr: CardId, spell: Option<CardId>, mana_only: bool) -> Res<bool> {
    if g.free_counter {
        return Ok(true); // practice mode: paid from the person's pool
    }
    if mana_only {
        // the mana cost through the pipeline; a Phyrexian symbol it left out because the mana was missing (Mental Misstep's
        // {U/P}: not a second alternative cost, CR 107.4f) is paid with 2 life, after the mana
        let (cg, cp) = counter_price(g, ctr, spell, q);
        return crate::engine::mana::pay_price(g, q, ctr, cg, &cp, false);
    }
    let t = g.db.get(ctr).tags.clone();
    // a cast without paying the mana cost still pays the cost increases (Defense Grid): `altcost::tax`
    let tax_free_cast = (t.has(Tag::Fierce) && commander_out(g, q))
        || t.has(Tag::Pact)
        || (t.has(Tag::Fon) && g.active != Some(q) && !blue_in_hand(g, q, ctr).is_empty());
    if tax_free_cast && !altcost::pay_tax(g, q, ctr)? {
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
    let (cg, cp) = counter_price(g, ctr, spell, q);
    if t.has(Tag::Free) && !crate::engine::mana::can_pay_price(g, q, ctr, cg, &cp, false) {
        let blues = blue_in_hand(g, q, ctr);
        if blues.is_empty() || !may_pay_life(g, q, 1) || !altcost::pay_tax(g, q, ctr)? {
            return Ok(false);
        }
        pitch(g, blues)?;
        lose_life(g, q, 1, Some(q), "other", None)?;
        return Ok(true);
    }
    if altcost::use_alt(g, q, ctr, spell, cg, &cp) {
        return altcost::pay_alt(g, q, ctr, spell); // Daze, Flare of Denial, Disrupting Shoal, Mindbreak Trap
    }
    crate::engine::mana::pay_price(g, q, ctr, cg, &cp, false)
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
/// from an opponent's life payment can then counter the spell that caused it. Held only at a table with an Emet-Selch, so
/// every other table's casts are paid as before
pub fn paying<T>(g: &mut Game, f: impl FnOnce(&mut Game) -> Res<T>) -> Res<T> {
    if !gycast::emet_at_table(g) {
        return f(g);
    }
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
    if !g.player(q).hand.contains(&ctr) && counter_on_top(g, q) == Some(ctr) {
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
        let r = cast_counter_spell_core(g, q, ctr, target, also, None);
        if !matches!(r, Ok(true))
            && let Some(i) = g.player(q).hand.iter().position(|&x| x == ctr)
        {
            g.player_mut(q).hand.remove(i);
            g.player_mut(q).library.push(ctr);
        }
        return r;
    }
    // --- gycast P2c: a counterspell the graveyard lets q cast (`gycast::counter_permission`)
    let gp = if g.player(q).hand.contains(&ctr) { None } else { gycast::counter_permission(g, q, ctr) };
    cast_counter_spell_core(g, q, ctr, target, also, gp)
}

/// `cast_counter_spell_with` for a counterspell in the graveyard under a permission the caller already found (a person's cast,
/// which pays before the spell is cast: the permission is the one the costs were paid under)
pub fn cast_counter_spell_from_gy(
    g: &mut Game,
    q: PlayerId,
    ctr: CardId,
    target: u32,
    also: &[u32],
    gp: gycast::Gyp,
) -> Res<bool> {
    cast_counter_spell_core(g, q, ctr, target, also, Some(gp))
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
    target: u32,
    also: &[u32],
    gp: Option<gycast::Gyp>,
) -> Res<bool> {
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
    if !paying(g, |g| pay_counter_mode(g, q, ctr, t.card, mana_only))? {
        flush_if_idle(g)?;
        return Ok(false);
    }
    let spree = crate::impls::bulk_blue::spree_extra(g, q, ctr)?; // Phantom Interference: the Spirit mode too
    let mut ctx = Ctx { counter: Some(target), spells: also.to_vec(), ..Ctx::default() };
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
    paying(g, |g| on_cast(g, q, spell))?; // (the triggers of the cast, and of its payment, go on the stack above it)
    let name = g.db.get(spell).name.to_string();
    let it = new_item(g, q, Some(spell), ctx.clone(), zone, t.imp.max(6.0), StackKind::Spell, name);
    let out = stack_window_item(g, q, it)?; // --- card-models-2: its target may have been changed (Redirect Lightning)
    if !out.countered {
        if spree {
            crate::impls::bulk_blue::spirit_token(g, q)?;
        }
        let target = out.ctx.counter.unwrap_or(target);
        // a person's Mindbreak Trap exiles the spells they chose; the AI's exiles every other spell that is not its own
        let chosen =
            (crate::human::is_human(g, q) && &*g.db.get(ctr).name == "Mindbreak Trap").then_some(&out.ctx.spells[..]);
        resolve_counter_x(g, q, ctr, target, chosen)?;
        if gp.is_some() {
            g.player_mut(q).exile.push(ctr); // exiled instead of the graveyard (an instant or sorcery, never a creature)
        } else if g.db.get(ctr).creature {
            // Mystic Snake / Venser: the counter is a creature
            g.skip_etb = &*g.db.get(ctr).name == "Venser, Shaper Savant";
            let r = enter(g, q, ctr, Enter { was_cast: true, ..Enter::default() });
            g.skip_etb = false;
            r?;
        } else {
            g.player_mut(q).gy.push(ctr);
        }
    } else if gp.is_some() {
        crate::engine::cast::countered_to_zone(g, q, ctr, zone, &ctx, out.countered_by)?; // exile, or where the counter sends it
    } else {
        g.player_mut(q).gy.push(ctr);
    }
    Ok(true)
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
        // one spell: an unpaid ward on a creature to return counters the counter mode too (CR 702.21a)
        return crate::engine::damage::targeted(g, q, &bounce, |g| {
            if n > 0 {
                resolve_counter_with(g, q, ctr, target, Some(3 * n as i32), None)?;
            }
            crate::human::confluence::rest(g, q, &bounce, draws)
        });
    }
    resolve_counter_with(g, q, ctr, target, None, None)
}

/// `resolve_counter` for a counterspell with a person's chosen further targets (Mindbreak Trap; None: the AI's rule)
fn resolve_counter_x(g: &mut Game, q: PlayerId, ctr: CardId, target: u32, chosen: Option<&[u32]>) -> Res {
    if chosen.is_none() {
        return resolve_counter(g, q, ctr, target);
    }
    resolve_counter_with(g, q, ctr, target, None, chosen)
}

/// `resolve_counter`, with a soft counter's amount given (None: the card's own)
fn resolve_counter_with(
    g: &mut Game,
    q: PlayerId,
    ctr: CardId,
    target: u32,
    soft_n: Option<i32>,
    chosen: Option<&[u32]>,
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
    if crate::engine::values::veil_shield(g, p) && &*g.db.get(ctr).name != "Mindbreak Trap" && !returns_spell(g, ctr) {
        // Veil of Summer: the spell can't be countered, so the counterspell does nothing (Mindbreak Trap exiles)
        let (sn, cn) = (g.db.get(c).name.to_string(), g.db.get(ctr).name.to_string());
        crate::glog!(g, "    {sn} can't be countered (Veil of Summer): {cn} does nothing");
        return Ok(());
    }
    let d = g.db.get(ctr);
    let mut soft = soft_n.unwrap_or_else(|| d.tags.int(Tag::Soft).unwrap_or(0));
    if &*d.name == "Flusterstorm" {
        // storm: a copy per spell cast before it this turn
        soft = g.players.iter().filter(|x| x.alive).map(|x| crate::engine::cast::casts_this_turn(g, x.id)).ssum() - 1;
    }
    if soft > 0 && can_pay(g, p, soft as u32, "", false) {
        // Spell Pierce / Mystic Confluence: pay and it resolves (a person may decline)
        let ctr_name = g.db.get(ctr).name.to_string();
        let paid = if crate::human::is_human(g, p) {
            crate::human::choices::pay_tax(g, p, soft as u32, &ctr_name)?
        } else {
            pay(g, p, soft as u32, "", false)?
        };
        if paid {
            crate::glog!(g, "    {} pays {}", g.player(p).name, soft);
            return Ok(());
        }
    }
    let verb = if returns_spell(g, ctr) { "returns" } else { "counters" };
    crate::glog!(g, "    {} {verb} {} with {}", g.player(q).name, g.db.get(c).name, g.db.get(ctr).name);
    counter_side_effects(g, q, p, ctr)?;
    if &*g.db.get(ctr).name == "Mana Drain" {
        g.player_mut(q).drain_mana += g.db.get(c).cmc;
    }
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

/// The look-ahead: finish a copied game's stack at once (no more responses), top first, then the triggers waiting
/// to go on it. Python's `settle_stack`.
pub fn settle_stack(g: &mut Game) -> Res {
    while !g.over {
        let Some(it) = g.stack.pop() else { break };
        let p = it.controller;
        if it.countered {
            if it.kind != StackKind::Spell {
                continue;
            }
            let c = crate::impls::faces::real(g, it.card.unwrap());
            let o = it.ctx.owner.unwrap_or(p); // a card cast from another player's deck goes back to theirs
            let land = g.db.get(c).land;
            let to_gy = crate::engine::cast::countered_to_gy(g, &it.zone, &it.ctx, it.countered_by, land);
            if g.player(p).is_commander(c) {
                if to_gy {
                    crate::engine::zones::gy_arrival(g, o, c, false); // its graveyard trigger, then the command zone
                }
                g.player_mut(p).set_cmd_zone(c, true);
            } else if it.ctx.gy_exile {
                // --- gycast: exiled instead of reaching the graveyard, but a counter that sends it to the library or the hand
                // (or exiles it itself) decides first: the same destinations as the live path
                crate::engine::cast::countered_to_zone(g, p, c, &it.zone, &it.ctx, it.countered_by)?;
            } else if it.zone == "gy"
                || it.ctx.exile_after
                || (!to_gy
                    && it.countered_by.is_some_and(|x| g.db.get(x).tag(Tag::Ctrexile) || g.db.get(x).tag(Tag::Fon)))
            {
                g.player_mut(o).exile.push(c);
            } else if !land {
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
            let shielded = g.stack.iter().any(|x| {
                x.id == tgt && x.kind == StackKind::Spell && crate::engine::values::veil_shield(g, x.controller)
            });
            if let Some(x) = g.stack.iter_mut().find(|x| x.id == tgt && !shielded) {
                x.countered = true;
                x.countered_by = Some(c);
            }
            let card = crate::impls::faces::real(g, c); // a face (Spite) goes back to being the card
            if it.ctx.gy_exile || it.zone == "gy" {
                g.player_mut(it.ctx.owner.unwrap_or(p)).exile.push(card); // --- gycast P2c: a counterspell cast from the graveyard
            } else {
                g.player_mut(it.ctx.owner.unwrap_or(p)).gy.push(card);
            }
            continue;
        }
        if g.db.get(c).perm && !it.generic {
            enter(g, p, c, Enter { was_cast: true, finality: it.ctx.finality, ..Enter::default() })?; // (--- gycast: Noctis)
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
        g.player_mut(p).delayed_draws += 2;
        g.player_mut(q).delayed_draws += 1;
    }
    if t.has(Tag::Undermine) {
        lose_life(g, p, 3, Some(q), "triggers", Some(false))?; // life loss, not damage
    }
    if t.has(Tag::Swan) {
        make_tokens(g, p, Tokens { fly: true, ..Tokens::new(1, 2) })?; // Swan Song gives the caster a Bird
    }
    if name == "Absorb" {
        gain(g, q, 3)?;
    }
    if name == "Amazing Acrobatics" {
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
            if !pay_counter_mode(g, q, ctr, spell, gycast::counter_mana_only(&gp))? {
                return Ok(false);
            }
            let pl = g.player_mut(q);
            let Some(i) = pl.gy.iter().position(|&c| c == ctr) else { return Ok(false) };
            pl.gy.remove(i);
            pl.exile.push(ctr);
            if let gycast::Gyp::Way(w) = &gp {
                gycast::spend(g, &Ctx { gy_once: w.once, ..Ctx::default() });
            }
            g.player_mut(q).spells_this_turn += 1;
            on_cast(g, q, ctr)?;
            let pl = g.player_mut(q);
            pl.stat("counters_cast", 1);
            pl.cast_names.insert(ctr);
            return Ok(true);
        }
        g.player_mut(q).library.pop();
        g.player_mut(q).hand.push(ctr);
    }
    let paid = pay_counter(g, q, ctr, spell);
    if !matches!(paid, Ok(true)) {
        if from_top && let Some(i) = g.player(q).hand.iter().position(|&x| x == ctr) {
            g.player_mut(q).hand.remove(i);
            g.player_mut(q).library.push(ctr);
        }
        return paid;
    }
    let pl = g.player_mut(q);
    let Some(i) = pl.hand.iter().position(|&c| c == ctr) else { return Ok(false) };
    pl.hand.remove(i);
    if g.db.get(ctr).creature {
        // Mystic Snake / Venser: the counter is a creature
        g.skip_etb = &*g.db.get(ctr).name == "Venser, Shaper Savant";
        let r = enter(g, q, ctr, Enter { was_cast: true, ..Enter::default() });
        g.skip_etb = false;
        r?;
    } else {
        g.player_mut(q).gy.push(ctr);
    }
    g.player_mut(q).spells_this_turn += 1;
    on_cast(g, q, ctr)?;
    let pl = g.player_mut(q);
    pl.stat("counters_cast", 1);
    pl.cast_names.insert(ctr);
    Ok(true)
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
            crate::human::human::step_priority(g, q, step, defender, attackers)?;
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
