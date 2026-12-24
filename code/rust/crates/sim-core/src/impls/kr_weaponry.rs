//! Thran Weaponry and Galvanic Key, with the Voltaic Key loop, for JD's Karn, Legacy Reforged deck (2026-11-29).
//!
//! **Thran Weaponry** ({4} artifact; Echo {4}; "you may choose not to untap this artifact during your untap step";
//! "{2}, {T}: all creatures get +2/+2 for as long as this artifact remains tapped"):
//! - *The pump*: each activation that resolves while Weaponry is tapped is its own continuous effect (CR 611.2c): +2/+2
//!   for the creatures on the battlefield at that moment (both sides; creatures that enter later get nothing from it),
//!   for as long as Weaponry stays tapped. `DataKey::Pump` on Weaponry holds one record per resolved activation, the
//!   list of the creatures it covers, and `weaponry_pt` (the `creature_pt` hook, on while `Game::pump_live`) gives a
//!   creature +2/+2 for each record that names it. An effect ends for good when Weaponry untaps, leaves the
//!   battlefield or phases out: `end_expired` (called from `life::check_state`, which runs after every resolution and
//!   action, and at the end of the untap step) discards the records of a Weaponry that is not on the battlefield,
//!   phased out or untapped, so a later re-tap or phase-in revives nothing, whatever untapped it (`untapped` also
//!   discards them at once for the Keys, Unwinding Clock and a new activation). The read itself needs Weaponry tapped,
//!   on the battlefield and phased in. An activation that resolves while Weaponry is untapped or gone does nothing
//!   (`resolve_pump`).
//! - *Echo*: at the upkeep of a controller it has not yet been processed for (`DataKey::Echo` names the controller it
//!   was last handled for, so a change of control makes it due again; entering sets nothing), sacrifice it unless {4}
//!   is paid; a permanent whose controller changed in response is not sacrificed by the old one. A person is asked (Karn's mana pays: echo is neither a spell nor a nonartifact cost); the AI pays
//!   only when it holds an untapper (a Voltaic Key or Galvanic Key, on the battlefield or in hand) and Karn is out.
//!   When both triggers wait at the same upkeep the AI resolves Karn's mana trigger first (`karn_first`); a person
//!   orders them.
//! - *The untap choice*: a person is asked at their untap step (`stays_tapped`) while Weaponry has its abilities; the AI always untaps. Unwinding
//!   Clock's untap in an opponent's untap step is not a choice and ends the pump.
//!
//! **Galvanic Key** (flash; {3}, {T}: untap target artifact): a person's option is in `human/abilities.rs`; the AI uses
//! it in the loop below, and casts it with flash at the end of an opponent's turn (`flash_eot`) or in the loop.
//!
//! **The AI's loop** (`weaponry_pump_lethal`, called once blockers are declared, with Hellkite's pump): only when the
//! pump makes the unblocked damage lethal by the engine's own checks (`dmg_to_player`: fog, prevention, Gisela, shields, loss prevention; life and 21 commander damage apart) and the
//! untappers it has now reach the number of activations needed, and the mana pays for all of them. It puts every
//! activation on the stack first, untapping Weaponry in response to each one but the last, then lets them resolve
//! top first, so every one resolves with Weaponry tapped and the pumps stack (+2n/+2n). Untappers: each ready Voltaic
//! Key ({1}) and Galvanic Key ({3}) on the battlefield and a Galvanic Key in hand it can cast with flash ({2} more);
//! each gives one untap of Weaponry (a Key untapping the other Key restores one untap for each one spent), so two Keys
//! make three activations. While the plan and the payments run, the untappers are held tapped so the mana engine
//! does not spend a Key as a mana source (Voltaic Key's untap chain). Nothing else is done with Weaponry: a pump that
//! is not lethal is never activated.
//!
//! **The gate** (JD, 2026-11-29): the pump stays on every creature, the surviving opponents' too, until Weaponry untaps, so
//! the loop starts only if (1) the defender is the last living opponent (the kill ends the game), or (2) the AI controls an
//! Unwinding Clock (it untaps Weaponry in each other player's untap step), or (3) a Key on the battlefield can be held back:
//! the plan then has one untap fewer (two Keys: two activations, +4/+4), the held Key's mana is kept in reserve, and
//! `end_of_combat` (from `combat::combat`, after the damage) untaps Weaponry with it, so the pump ends before any opponent's
//! turn. Otherwise nothing is done. Limit: if the held-back Key is countered or removed, or Weaponry is gone, the pump stays
//! until Weaponry untaps in its controller's untap step.

use crate::cards::{CardDb, Colors};
use crate::engine::combat::{poison_hit, tap_sick};
use crate::engine::mana::{can_pay, can_pay_spell, cost_of, pay};
use crate::engine::stack::{abilities_answered, ability_run, drop_held, hold_ability, settle_held, trigger_window};
use crate::engine::values::{
    cmd_dmg_by, colors_of, epow, hand_proper, is_artifact_perm, protected_from, shielded, stopped, untargetable,
    untargetable_by_its_controller,
};
use crate::engine::zones::die;
use crate::flow::Res;
use crate::hooks::{Action, Event, Registry, Src, TrigAct, Trigger};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, StackItem, StackKind, Val};

pub const WEAPONRY: &str = "Thran Weaponry";
pub const GALVANIC: &str = "Galvanic Key";
pub const VOLTAIC: &str = "Voltaic Key";
const KARN: &str = "Karn, Legacy Reforged";

const ECHO: u32 = 4;

/// the generic mana of the activation of Weaponry, Voltaic Key or Galvanic Key `m` as p pays it: Forensic Gadgeteer's {1}
/// and {2} for each Power Artifact on `m`, together never under {1} (`act_cost`); echo is not an activation
pub fn weaponry_cost(g: &Game, p: PlayerId, m: PermId) -> u32 {
    crate::impls::t45_urza_yawgmoth::act_cost(g, p, m, 2, 0)
}

pub fn voltaic_cost(g: &Game, p: PlayerId, m: PermId) -> u32 {
    crate::impls::t45_urza_yawgmoth::act_cost(g, p, m, 1, 0)
}

pub fn galvanic_cost(g: &Game, p: PlayerId, m: PermId) -> u32 {
    crate::impls::t45_urza_yawgmoth::act_cost(g, p, m, 3, 0)
}

/// the untap of a Galvanic Key still in hand, for the AI's plan: it has no permanent, so no Power Artifact can be on it
/// (Forensic Gadgeteer's discount only); the Key that comes out is charged by `galvanic_cost` with its own permanent
fn galvanic_hand_cost(g: &Game, p: PlayerId) -> u32 {
    crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 3, 0)
}

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn named(g: &Game, m: PermId, name: &str) -> bool {
    g.perm(m).ability_name(&g.db) == name
}

/// m is a Weaponry, its abilities on or not (its echo history follows the permanent)
fn is_weaponry(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| &*g.db.get(c).name == WEAPONRY)
}

/// can p's permanent `m` pay its {T} cost and be activated now: it is on the battlefield, p's, untapped, has its
/// abilities, is not summoning sick (an artifact animated this turn) and no lock (Pithing Needle ...) stops it
pub fn ready(g: &Game, p: PlayerId, m: PermId) -> bool {
    live(g, m)
        && g.perm(m).owner == p
        && !g.perm(m).tapped
        && !g.perm(m).neutered
        && !tap_sick(g, m)
        && !stopped(g, g.perm(m).name) // Disruptor Flute names it (its activation is not a spell: no tax)
        && !crate::cardcode::ability_locked(g, m, p)
}

// ================================================================== the pump
/// the records of Weaponry `w`'s resolved activations still in force: each is the list of the creatures it covers
fn effects(g: &Game, w: PermId) -> &[Val] {
    match g.mark(w, DataKey::Pump) {
        Some(Val::List(v)) => v,
        _ => &[],
    }
}

/// how many activations of Weaponry `m` resolved while it stayed tapped and are still in force
pub fn pump_count(g: &Game, m: PermId) -> i64 {
    effects(g, m).len() as i64
}

/// `m` untapped: every pump of Thran Weaponry ends ("for as long as it remains tapped"), at once. Called where the Keys,
/// Unwinding Clock and a new activation untap or tap it; every other untap is caught by `end_expired`
pub fn untapped(g: &mut Game, m: PermId) {
    g.unmark(m, DataKey::PumpEnd); // a Key held back to end this pump has nothing left to end
    if g.unmark(m, DataKey::Pump).is_some() {
        g.bf_ver += 1;
    }
}

/// discard for good the pump records of every Weaponry that is gone, phased out or untapped (called by
/// `life::check_state` and at the end of the untap step): the duration "for as long as it remains tapped" has ended, and
/// tapping it again, or phasing it in, does not bring the effect back. A Weaponry that is not on the battlefield keeps no
/// record anyone reads, so only the live permanents are visited
pub fn end_expired(g: &mut Game) {
    if !g.pump_live {
        return;
    }
    let mut ended = vec![];
    for q in 0..g.players.len() {
        for m in g.field(PlayerId(q as u8)) {
            let x = g.perm(m);
            if g.mark(m, DataKey::Pump).is_some() && !(x.on_bf && !x.phased && x.tapped) {
                ended.push(m);
            }
        }
    }
    for m in ended {
        untapped(g, m);
    }
    // no record left anywhere: the gates of `boundary` and `weaponry_pt` close again (`resolve_pump` opens them)
    g.pump_live =
        (0..g.players.len()).any(|q| g.field(PlayerId(q as u8)).iter().any(|&m| g.mark(m, DataKey::Pump).is_some()));
}

/// the effect of one resolving activation: +2/+2 to the creatures on the battlefield now (a record of which they are) while
/// Weaponry stays tapped. False (and nothing) when it is untapped, gone or phased out as the activation resolves
pub fn resolve_pump(g: &mut Game, w: PermId) -> bool {
    if !live(g, w) || !g.perm(w).tapped {
        crate::glog!(g, "    Thran Weaponry's ability does nothing (it is not tapped)");
        return false;
    }
    // creatures on the battlefield now: nonland permanents and lands (a land creature, Dryad Arbor, is only in `lands`; a
    // token land can be in both lists: no duplicates)
    let mut covered: Vec<Val> = vec![];
    for q in g.players.iter().filter(|q| q.alive) {
        for &m in q.perms.iter().chain(q.lands.iter()) {
            if live(g, m) && g.is_creature(m) && !covered.contains(&Val::Perm(m)) {
                covered.push(Val::Perm(m));
            }
        }
    }
    let mut all: Vec<Val> = effects(g, w).to_vec();
    all.push(Val::List(covered));
    let n = all.len();
    g.printed_mut(w).data.set(DataKey::Pump, Val::List(all));
    g.pump_live = true;
    g.selfpt = true;
    g.bf_ver += 1;
    crate::glog!(g, "    Thran Weaponry: the creatures get +2/+2 while it stays tapped ({n} activation(s) in force)");
    true
}

/// `creature_pt`: +2/+2 for each resolved activation of a Weaponry that is still tapped whose record names this creature
fn weaponry_pt(g: &Game, m: PermId) -> (i32, i32) {
    if !g.pump_live {
        return (0, 0);
    }
    let me = Val::Perm(m);
    let mut n: usize = 0;
    for q in &g.players {
        // (a Weaponry an Aura made a land is listed with the lands: the pump it resolved goes on)
        for &x in q.perms.iter().chain(q.lands.iter().filter(|&&l| g.perm(l).land_was.is_some())) {
            let y = g.perm(x);
            if y.on_bf && !y.phased && y.tapped {
                n += effects(g, x).iter().filter(|e| matches!(e, Val::List(v) if v.contains(&me))).count();
            }
        }
    }
    let k = (2 * n).min(1 << 20) as i32;
    (k, k)
}

fn weaponry_enters(g: &mut Game, _p: PlayerId, _m: PermId) -> Res {
    g.selfpt = true; // the pump is read through `creature_pt`
    Ok(())
}

// ================================================================== echo and the untap step
/// does p hold an untapper: a Voltaic Key or Galvanic Key on the battlefield or in the real hand
fn holds_untapper(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| live(g, m) && (named(g, m, VOLTAIC) || named(g, m, GALVANIC)))
        || hand_proper(g, p).iter().any(|&c| matches!(&*g.db.get(c).name, VOLTAIC | GALVANIC))
}

fn karn_out(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| live(g, m) && named(g, m, KARN))
}

/// p's commander is on the battlefield and phased in
fn commander_live(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| g.perm(m).is_cmd && live(g, m))
}

/// what the AI keeps untapped while it pays for something else: the Keys on p's battlefield, which the mana engine would
/// otherwise spend as mana sources (Voltaic Key's untap chain), and Thran Weaponry itself (Urza's "tap an untapped
/// artifact for mana"), whose {T} is a cost of its own ability
fn reserved(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| live(g, m) && (named(g, m, VOLTAIC) || named(g, m, GALVANIC) || named(g, m, WEAPONRY)))
        .collect()
}

/// tap the untapped ones of `keep` so the mana engine cannot spend them as mana sources; the ones tapped are returned
fn hold_down(g: &mut Game, keep: &[PermId]) -> Vec<PermId> {
    let held: Vec<PermId> = keep.iter().copied().filter(|&k| !g.perm(k).tapped).collect();
    for &k in &held {
        g.perm_mut(k).tapped = true;
    }
    held
}

fn release(g: &mut Game, held: Vec<PermId>) {
    for k in held {
        g.perm_mut(k).tapped = false;
    }
}

fn payable(g: &mut Game, p: PlayerId, n: u32) -> bool {
    let keep = reserved(g, p);
    let held = hold_down(g, &keep);
    let ok = can_pay(g, p, n, "", false);
    release(g, held);
    ok
}

fn pay_guarded(g: &mut Game, p: PlayerId, n: u32) -> Res<bool> {
    let keep = reserved(g, p); // computed now: a Key cast a moment ago is on the battlefield and keeps its {T} for its own cost
    let held = hold_down(g, &keep);
    let ok = if can_pay(g, p, n, "", false) { pay(g, p, n, "", false) } else { Ok(false) };
    release(g, held);
    ok
}

/// Echo {4}: at p's upkeep when Weaponry came under their control since they last handled it (`DataKey::Echo` names the
/// controller it was last handled for). A person is asked; the AI pays when it holds an untapper and Karn is out (and has
/// the {4}, Karn's mana included)
fn echo_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner || !live(g, src) || g.perm(src).data.get(DataKey::Echo) == Some(&Val::Player(p)) {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "echo {4}: sacrifice it unless you pay", Some(3.0))? {
        g.perm_mut(src).data.set(DataKey::Echo, Val::Player(p));
        return Ok(());
    }
    g.perm_mut(src).data.set(DataKey::Echo, Val::Player(p));
    if g.perm(src).owner != p || !live(g, src) {
        return Ok(()); // it changed hands (or left) in response: p can neither pay for it nor sacrifice it
    }
    let name = g.player(p).name;
    let pays = if crate::human::is_human(g, p) {
        crate::human::mana::pay_tax_ask(
            g,
            p,
            ECHO,
            "Thran Weaponry's echo",
            Some("Thran Weaponry: pay its echo cost {4}? (otherwise sacrifice it)".to_string()),
        )?
    } else {
        holds_untapper(g, p) && karn_out(g, p) && pay_guarded(g, p, ECHO)?
    };
    if pays {
        crate::glog!(g, "    {} pays {{4}} for Thran Weaponry's echo", name);
    } else if live(g, src) && g.perm(src).owner == p {
        crate::glog!(g, "    {} doesn't pay Thran Weaponry's echo", name);
        die(g, src, "sac")?;
    }
    Ok(())
}

/// the untap step (p's): a person with a Weaponry that still has its abilities may choose not to untap it; the AI always
/// untaps it
pub fn stays_tapped(g: &mut Game, p: PlayerId, m: PermId) -> Res<bool> {
    if !named(g, m, WEAPONRY) || !g.perm(m).tapped || g.perm(m).neutered || !crate::human::is_human(g, p) {
        return Ok(false);
    }
    let keep = !crate::human::choices::yes_no(
        g,
        p,
        "Thran Weaponry: untap it? (if you don't, it stays tapped and its +2/+2 stays)",
    )?;
    if keep {
        crate::glog!(g, "  {} chooses not to untap Thran Weaponry", g.player(p).name);
    }
    Ok(keep)
}

/// the AI orders its upkeep triggers so that Karn's mana trigger resolves before Weaponry's echo: the {4} of the echo is
/// paid with Karn's mana. `on_top`: the list is the order they go on the stack (the last one resolves first); else the
/// order they run in (the first one runs first, when nobody could respond). A person orders their own
pub fn karn_first(g: &Game, real: &mut [Trigger], on_top: bool) {
    let is = |t: &Trigger, name: &str| {
        matches!(&t.act, TrigAct::Hook { event: Event::Upkeep, .. }) && t.src.is_some_and(|m| named(g, m, name))
    };
    if !real.iter().any(|t| is(t, WEAPONRY)) {
        return;
    }
    let mut i = 0;
    while i < real.len() {
        let mut j = i;
        while j < real.len() && real[j].controller == real[i].controller {
            j += 1;
        }
        if !crate::human::is_human(g, real[i].controller) && real[i..j].iter().any(|t| is(t, WEAPONRY)) {
            // stable: Karn's trigger goes last (on top of the stack) or first (run first)
            real[i..j].sort_by_key(|t| is(t, KARN) == on_top);
        }
        i = j;
    }
}

// ================================================================== targets, locks and a person's priority
/// can a Key of `controller` (of these colours) target artifact `t`: on the battlefield and phased in, an artifact, and not
/// shrouded, hexproof (an opponent's) or protected from the Key (its own controller's own shroud, Whispersilk Cloak or
/// Lightning Greaves too)
fn target_ok(g: &Game, controller: PlayerId, colors: Colors, t: PermId) -> bool {
    if !live(g, t) || !is_artifact_perm(g, t) {
        return false;
    }
    if g.perm(t).owner == controller {
        !untargetable_by_its_controller(g, t, colors)
    } else {
        !(untargetable(g, t) || protected_from(g, t, colors))
    }
}

/// can Key `src` (its controller's) target artifact `t` (`target_ok`)
pub fn key_target_ok(g: &Game, src: PermId, t: PermId) -> bool {
    target_ok(g, g.perm(src).owner, colors_of(g, src), t)
}

/// a Galvanic Key (card `c`) that p cast from hand could target Weaponry `w` once it is out
fn hand_target_ok(g: &Game, p: PlayerId, c: CardId, w: PermId) -> bool {
    target_ok(g, p, g.db.get(c).colors, w)
}

/// would a Galvanic Key that p cast from hand be unable to activate when it entered: a lock that names it (Pithing Needle) or
/// stops artifacts' abilities (Collector Ouphe, Karn, the Great Creator, Grand Abolisher, Myrel, Abeyance, split second)
fn hand_key_locked(g: &Game, p: PlayerId) -> bool {
    if crate::impls::t6_stax::needle_stops(g, GALVANIC)
        || stopped(g, GALVANIC) // Disruptor Flute
        || (g.locks_used && (crate::engine::cast::abilities_locked(g, p) || crate::engine::cast::split_second_up(g)))
    {
        return true;
    }
    g.players.iter().filter(|q| q.alive).any(|q| {
        q.perms.iter().any(|&m| {
            let y = g.perm(m);
            if y.cd.is_none() || y.phased || y.neutered {
                return false;
            }
            match y.ability_name(&g.db) {
                "Collector Ouphe" => true,
                "Karn, the Great Creator" => p != q.id,
                "Grand Abolisher" | "Myrel, Shield of Argive" => p != q.id && g.active == Some(q.id),
                _ => false,
            }
        })
    })
}

/// p holds a Galvanic Key in the real hand that they can cast now with flash and activate once it is out
fn hand_key(g: &Game, p: PlayerId) -> Option<CardId> {
    let c = hand_proper(g, p).into_iter().find(|&c| &*g.db.get(c).name == GALVANIC)?;
    let (gn, pips) = cost_of(g, p, c);
    (can_pay_spell(g, p, c, gn, &pips, false)
        && (!g.cast_checks() || crate::engine::cast::castable(g, p, c, "hand"))
        && !hand_key_locked(g, p)
        && !crate::engine::repl::enters_tapped(g, p, None)) // an artifact entering tapped (Blind Obedience) can't pay {T}
    .then_some(c)
}

/// the person's own Weaponry activation is on top of the stack and they can still act on it: a ready Key (in response it
/// untaps Weaponry), a Galvanic Key in hand they can flash in, or Weaponry itself untapped again (it can be activated once
/// more): they get priority on it whatever their auto-pass setting
pub fn person_window(g: &Game, q: PlayerId, top: &StackItem) -> bool {
    top.kind == StackKind::Ability
        && top.controller == q
        && top.ctx.source.is_some_and(|m| {
            live(g, m)
                && named(g, m, WEAPONRY)
                && (ready(g, q, m)
                    || g.player(q)
                        .perms
                        .iter()
                        .any(|&k| (named(g, k, VOLTAIC) || named(g, k, GALVANIC)) && ready(g, q, k))
                    || hand_key(g, q).is_some())
        })
}

/// Galvanic Key has flash: the AI casts it in the end-of-turn window before its own turn (`brain::end_of_turn_window`)
pub fn flash_eot(g: &Game, c: CardId) -> bool {
    &*g.db.get(c).name == GALVANIC
}

/// the AI's cast value of Thran Weaponry (a card-code priority: `data/plans/jin_gitaxias.toml` has no row for it): 40 with
/// its commander on the battlefield and an untapper on the battlefield or in the real hand, else 0 (not cast)
fn weaponry_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if commander_live(g, p) && holds_untapper(g, p) { 40 } else { 0 }
}

/// the AI's cast value of Galvanic Key: 45 with its commander on the battlefield, else 0 (Karn's mana pays for it; Voltaic
/// Key keeps its derived priority, as it is in other decks too)
fn galvanic_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if commander_live(g, p) { 45 } else { 0 }
}

// ================================================================== the AI's loop
/// one untap of Weaponry: a ready Key on the battlefield (and what its untap costs), or the Galvanic Key in hand (cast
/// with flash first: its cost and its untap)
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ut {
    Key(PermId, u32),
    Hand(CardId, u32),
}

impl Ut {
    fn cost(self) -> u32 {
        match self {
            Ut::Key(_, c) | Ut::Hand(_, c) => c,
        }
    }
}

fn untappers(g: &Game, p: PlayerId, w: PermId) -> Vec<Ut> {
    let mut out = vec![];
    for &m in &g.player(p).perms {
        if !ready(g, p, m) || !key_target_ok(g, m, w) {
            continue;
        }
        if named(g, m, VOLTAIC) {
            out.push(Ut::Key(m, voltaic_cost(g, p, m)));
        } else if named(g, m, GALVANIC) {
            out.push(Ut::Key(m, galvanic_cost(g, p, m)));
        }
    }
    if let Some(c) = hand_key(g, p).filter(|&c| hand_target_ok(g, p, c, w)) {
        let (gn, pips) = cost_of(g, p, c);
        out.push(Ut::Hand(c, gn + pips.chars().count() as u32 + galvanic_hand_cost(g, p)));
    }
    out.sort_by_key(|u| u.cost()); // the cheap Voltaic Key first
    out
}

/// the combat damage `a`, unblocked, deals to player `d` with `extra` more power, through what the combat engine applies
/// (`combat::resolve_blocks`): source and Dovin prevention, Trance Kuja's doubling, a fog (Spore Frog), Gisela, a
/// shield on the defender (Glacial Chasm, The One Ring, Serra's Emissary, Heroic Sacrifice, Pariah). Plain damage only:
/// an infect or toxic attacker is not counted (the AI wants the sure kill)
fn dmg_to_player(g: &Game, p: PlayerId, d: PlayerId, a: PermId, extra: i32) -> i32 {
    if poison_hit(g, a) > 0 || crate::engine::repl::source_prevented(g, a) || crate::engine::repl::dovin(g, a) {
        return 0;
    }
    let ds = if crate::engine::combat::double_strike(g, a) { 2 } else { 1 };
    let mut dmg = (epow(g, a) + extra).max(0).saturating_mul(ds);
    dmg = dmg.saturating_mul(crate::impls::kuja::flare_star(g, Some(a)));
    if dmg > 0 && g.fog == Some(g.turn_stamp()) && !g.unpreventable() {
        return 0;
    }
    dmg = crate::impls::t3_aurelia::gisela_scale(g, d, dmg);
    if dmg > 0
        && (crate::engine::life::prevents_damage(g, d, Some(p))
            || crate::impls::t12_kaalia_sythis::emissary_shields(g, d)
            || crate::impls::t0_captain::sac_active(g, d).is_some()
            || crate::impls::t12_lightpaws::pariah_of(g, d).is_some())
    {
        return 0;
    }
    dmg
}

/// do the unblocked attackers `free` kill `d` if each has `extra` more power: their damage reaches d's life (not while
/// life is locked: Flare of Fortitude, Teferi's Protection), or the commander among them reaches 21 commander damage
/// (which a life lock does not stop). Never against a player who can't lose (Platinum Angel, Herald of Eternal Dawn)
fn lethal_with(g: &Game, p: PlayerId, d: PlayerId, free: &[PermId], extra: i32) -> bool {
    if shielded(g, d) || crate::impls::t0_giada::cant_lose(g, d) || crate::impls::t6_stax::grace_active(g, d) {
        return false;
    }
    let total: i32 = free.iter().map(|&a| dmg_to_player(g, p, d, a, extra)).fold(0, i32::saturating_add);
    // the life branch: not under a life lock, Phyrexian Unlife (0 or less life is no loss; refused conservatively) or Serra's
    // emblem (damage can't take the life below 1)
    let mut dealt = total;
    let floored = crate::impls::alela::serra_floor(g, d, &mut dealt);
    (!g.player(d).life_locked && !crate::impls::tymna_cards::unlife(g, d) && !floored && dealt >= g.player(d).life)
        || free
            .iter()
            .any(|&a| g.perm(a).is_cmd && cmd_dmg_by(g, d, p, a).saturating_add(dmg_to_player(g, p, d, a, extra)) >= 21)
}

/// the number of activations that kill `d` and the untaps they need, the cheapest that does, if the mana pays for it as one
/// legal payment (Weaponry and the Keys stay untapped to pay their own {T}). `held`: a Key kept out of the plan, with the
/// mana for its untap in reserve, to end the pump after combat damage
fn plan(
    g: &mut Game,
    p: PlayerId,
    d: PlayerId,
    w: PermId,
    free: &[PermId],
    held: Option<(PermId, u32)>,
) -> Option<(u32, Vec<Ut>)> {
    let mut ups = untappers(g, p, w);
    ups.retain(|u| !matches!((u, held), (Ut::Key(m, _), Some((h, _))) if *m == h));
    let reserve = held.map_or(0, |h| h.1);
    let mut cost = weaponry_cost(g, p, w) + reserve;
    for k in 0..=ups.len() {
        if k > 0 {
            cost += weaponry_cost(g, p, w) + ups[k - 1].cost();
        }
        let n = 1 + k as u32;
        if lethal_with(g, p, d, free, 2 * n as i32) {
            return payable(g, p, cost).then(|| (n, ups[..k].to_vec()));
        }
    }
    None
}

/// Weaponry `w` is untapped in response to the activation just put on the stack, with `u`. True if it untapped. `still` asks
/// whether the planned pump still kills: it is asked after a Key has been cast (the table may have answered the spell) and
/// before the Key's activation is paid for
fn use_untapper(g: &mut Game, p: PlayerId, w: PermId, u: Ut, still: &dyn Fn(&Game) -> bool) -> Res<bool> {
    let k = match u {
        Ut::Key(k, _) => k,
        Ut::Hand(c, _) => {
            // the Galvanic Key is cast with flash first (the table may counter it); the one that came out is the Key to use,
            // not a Galvanic Key that was already on the battlefield (the one held back, say)
            let before: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| named(g, m, GALVANIC)).collect();
            if !crate::ai::act::perform(g, p, &Action::Cast { card: c, zone: None })? {
                return Ok(false);
            }
            match g
                .player(p)
                .perms
                .iter()
                .copied()
                .find(|&m| named(g, m, GALVANIC) && !before.contains(&m) && ready(g, p, m))
            {
                Some(k) if still(g) => k,
                _ => return Ok(false), // not out, not usable, or the attack changed while it was cast: spend nothing more
            }
        }
    };
    activate_key(g, p, k, w)
}

/// Key `k` is activated (cost paid, tapped) to untap Weaponry `w`; true if `w` untapped
fn activate_key(g: &mut Game, p: PlayerId, k: PermId, w: PermId) -> Res<bool> {
    let cost = if named(g, k, VOLTAIC) { voltaic_cost(g, p, k) } else { galvanic_cost(g, p, k) };
    if !ready(g, p, k) || !key_target_ok(g, k, w) || !pay_guarded(g, p, cost)? {
        return Ok(false);
    }
    g.perm_mut(k).tapped = true; // the cost
    crate::glog!(g, "  {} activates {}: untap Thran Weaponry", g.player(p).name, g.perm(k).name);
    ability_run(g, p, Some(k), None, "untap Thran Weaponry", Some(4.0), Some(w), |g| {
        if key_target_ok(g, k, w) && g.perm(w).tapped {
            g.perm_mut(w).tapped = false;
            untapped(g, w);
            crate::glog!(g, "    Thran Weaponry untaps");
            crate::engine::life::check_state(g)?; // the pump has ended: creatures that need it die now
        }
        Ok(())
    })?;
    Ok(live(g, w) && !g.perm(w).tapped)
}

/// p controls an Unwinding Clock (it untaps p's artifacts in each other player's untap step)
fn clock_out(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| live(g, m) && !g.perm(m).neutered && named(g, m, "Unwinding Clock"))
}

/// the end of p's combat: a Key held back by the loop untaps Weaponry, so the pump ends before any opponent's turn (it
/// does nothing if the Key was countered or removed, or Weaponry is gone: the pump then stays until Weaponry untaps)
pub fn end_of_combat(g: &mut Game, p: PlayerId) -> Res {
    if !g.pump_live || crate::human::is_human(g, p) || g.over {
        return Ok(());
    }
    let held: Vec<(PermId, PermId)> = g
        .player(p)
        .perms
        .iter()
        .filter_map(|&w| match g.perm(w).data.get(DataKey::PumpEnd) {
            Some(Val::Perm(k)) if named(g, w, WEAPONRY) => Some((w, *k)),
            _ => None,
        })
        .collect();
    for (w, k) in held {
        g.perm_mut(w).data.remove(DataKey::PumpEnd);
        if live(g, w) && g.perm(w).tapped && g.perm(w).owner == p {
            activate_key(g, p, k, w)?;
        }
    }
    Ok(())
}

/// p's AI, once blocks are declared: pump with Thran Weaponry when the unblocked damage then kills `d` (see the module
/// doc). Everything is checked again as it goes; a loop cut short (a Key countered, Weaponry removed, an attacker gone so
/// that the pump is no longer lethal) resolves what is on the stack and spends nothing more
pub fn weaponry_pump_lethal(
    g: &mut Game,
    p: PlayerId,
    atk: &[PermId],
    d: PlayerId,
    assign: &[(PermId, PermId)],
    to_walker: &[(PermId, PermId)],
) -> Res {
    if crate::human::is_human(g, p) || g.over || !g.player(d).alive || d == p {
        return Ok(());
    }
    let Some(w) = g.player(p).perms.iter().copied().find(|&m| named(g, m, WEAPONRY) && ready(g, p, m)) else {
        return Ok(());
    };
    let free_of = |g: &Game| -> Vec<PermId> {
        atk.iter()
            .copied()
            .filter(|&a| {
                live(g, a)
                    && g.perm(a).owner == p
                    && !assign.iter().any(|x| x.0 == a)
                    && !to_walker.iter().any(|x| x.0 == a)
            })
            .collect()
    };
    let free = free_of(g);
    if free.is_empty() || lethal_with(g, p, d, &free, 0) {
        return Ok(()); // nothing to push through, or already lethal
    }
    // the pump stays on every creature until Weaponry untaps: it may be started only if the kill ends the game (d is the last
    // opponent), Unwinding Clock ends it in each opponent's untap step, or a Key is held back to untap Weaponry after
    // combat damage (one activation fewer)
    let unrestricted = g.opps(p).all(|q| q == d) || clock_out(g, p);
    let hold_back = if unrestricted {
        None
    } else {
        // the cheapest Key on the battlefield: its untap needs the least mana in reserve
        let h = untappers(g, p, w).into_iter().find_map(|u| if let Ut::Key(m, c) = u { Some((m, c)) } else { None });
        let Some(h) = h else { return Ok(()) };
        Some(h)
    };
    let Some((n, ups)) = plan(g, p, d, w, &free, hold_back) else { return Ok(()) };
    crate::glog!(
        g,
        "    {} uses Thran Weaponry for lethal: {} activation{} (+{}/+{})",
        g.player(p).name,
        n,
        if n == 1 { "" } else { "s" },
        2 * n,
        2 * n
    );
    let pump = 2 * n as i32;
    let still = |g: &Game| g.player(d).alive && lethal_with(g, p, d, &free_of(g), pump);
    let answered = abilities_answered(g, Some(p));
    let mut held: Vec<Option<u32>> = vec![]; // the activations on the stack
    let r = (|| -> Res {
        for i in 0..n as usize {
            // a response may have changed the attack: spend nothing more if the planned pump no longer kills
            if i > 0 && !still(g) {
                break;
            }
            if !ready(g, p, w) || !pay_guarded(g, p, weaponry_cost(g, p, w))? {
                break;
            }
            g.perm_mut(w).tapped = true; // the cost
            untapped(g, w); // it was untapped: a pump left from before has ended
            crate::glog!(g, "  {} activates Thran Weaponry", g.player(p).name);
            held.push(if answered {
                Some(hold_ability(g, p, w, "the creatures get +2/+2 while it stays tapped", 7.0))
            } else {
                None
            });
            if let Some(&u) = ups.get(i)
                && !use_untapper(g, p, w, u, &still)?
            {
                break; // it stays tapped: what is on the stack resolves
            }
        }
        // they resolve top first, every one while Weaponry is tapped
        while let Some(h) = held.pop() {
            let resolves = match h {
                Some(id) => settle_held(g, p, id)?,
                None => true,
            };
            if g.over {
                break;
            }
            if resolves {
                resolve_pump(g, w);
            }
        }
        Ok(())
    })();
    for id in held.into_iter().flatten() {
        drop_held(g, id); // an error cut the loop short
    }
    if let (Some((k, _)), true) = (hold_back, pump_count(g, w) > 0) {
        g.perm_mut(w).data.set(DataKey::PumpEnd, Val::Perm(k)); // `end_of_combat` untaps Weaponry with it
    }
    r
}

// ================================================================== echo history
/// permanent `m` is changing hands (called where control changes: `control::note_phase_holder`, the steal effects): a Thran
/// Weaponry's echo is due again for its new controller, however often it was handled before
pub fn control_changed(g: &mut Game, m: PermId) {
    if is_weaponry(g, m) {
        g.perm_mut(m).data.remove(DataKey::Echo);
    }
}

/// p's upkeep (after its upkeep triggers were queued): a Weaponry of p's whose abilities are off or that is phased out had
/// no echo trigger at this upkeep, and it can no longer come under p's control "since the beginning of p's last upkeep" at
/// the next one: mark it handled for p. Only the permanents with card code (`Game::hooks`) are visited
pub fn echo_lapse(g: &mut Game, p: PlayerId) {
    let lapsed: Vec<PermId> = g
        .hooks
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf && x.owner == p && (x.phased || x.neutered) && is_weaponry(g, m)
        })
        .collect();
    for m in lapsed {
        g.perm_mut(m).data.set(DataKey::Echo, Val::Player(p));
    }
}

/// a completed ability effect (and each of its copies) is done: with a Weaponry pump in the game, the duration cleanup and
/// the state-based actions run before anyone gets priority (Rings of Brighthearth copies, walker abilities, Tezzeret's
/// untap); a no-op in every game where no pump has resolved
pub fn boundary(g: &mut Game) -> Res {
    if g.pump_live { crate::engine::life::check_state(g) } else { Ok(()) }
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, WEAPONRY)?;
    c.as_enters = Some(weaponry_enters);
    c.upkeep = Some(echo_upkeep);
    c.prio = Some(weaponry_prio);
    r.card(db, GALVANIC)?.prio = Some(galvanic_prio);
    r.creature_pt.push(weaponry_pt);
    Ok(())
}
