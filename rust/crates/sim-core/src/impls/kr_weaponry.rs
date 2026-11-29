//! Thran Weaponry and Galvanic Key, with the Voltaic Key loop, for JD's Karn, Legacy Reforged deck (2026-11-29).
//!
//! **Thran Weaponry** ({4} artifact; Echo {4}; "you may choose not to untap this artifact during your untap step";
//! "{2}, {T}: all creatures get +2/+2 for as long as this artifact remains tapped"):
//! - *The pump*: each activation that resolves while Weaponry is tapped is its own continuous effect, +2/+2 for every
//!   creature on the battlefield (both sides, and the ones that enter later), for as long as it stays tapped. The
//!   effects stack, so `DataKey::Pump` on Weaponry is their count, read as `+2n/+2n` by the `creature_pt` hook
//!   (`weaponry_pt`, on while `Game::pump_live`). The count is cleared the moment Weaponry untaps (`untapped`: the
//!   untap step, Unwinding Clock, a Key's untap) and the read needs Weaponry tapped, on the battlefield and phased in
//!   (so a Weaponry that left, phased out or is untapped by anything else pumps nothing). An activation that resolves
//!   while Weaponry is untapped or gone does nothing (`resolve_pump`).
//! - *Echo*: at the first upkeep after it came under its controller's control (`echo_upkeep`), sacrifice it unless
//!   {4} is paid. A person is asked (Karn's mana pays: echo is neither a spell nor a nonartifact cost); the AI pays
//!   only when it holds an untapper (a Voltaic Key or Galvanic Key, on the battlefield or in hand) and Karn is out.
//!   When both triggers wait at the same upkeep the AI resolves Karn's mana trigger first (`karn_first`); a person
//!   orders them.
//! - *The untap choice*: a person is asked at their untap step (`stays_tapped`); the AI always untaps. Unwinding
//!   Clock's untap in an opponent's untap step is not a choice and ends the pump.
//!
//! **Galvanic Key** (flash; {3}, {T}: untap target artifact): a person's option is in `human/abilities.rs`; the AI uses
//! it in the loop below, and casts it with flash at the end of an opponent's turn (`flash_eot`) or in the loop.
//!
//! **The AI's loop** (`weaponry_pump_lethal`, called once blockers are declared, with Hellkite's pump): only when the
//! pump makes the unblocked damage lethal (21 commander damage from the commander, or the defender's life) and the
//! untappers it has now reach the number of activations needed, and the mana pays for all of them. It puts every
//! activation on the stack first, untapping Weaponry in response to each one but the last, then lets them resolve
//! top first, so every one resolves with Weaponry tapped and the pumps stack (+2n/+2n). Untappers: each ready Voltaic
//! Key ({1}) and Galvanic Key ({3}) on the battlefield and a Galvanic Key in hand it can cast with flash ({2} more);
//! each gives one untap of Weaponry (a Key untapping the other Key restores one untap for each one spent), so two Keys
//! make three activations. While the plan and the payments run, the untappers are held tapped so the mana engine
//! does not spend a Key as a mana source (Voltaic Key's untap chain). Nothing else is done with Weaponry: a pump that
//! is not lethal is never activated.

use crate::cards::CardDb;
use crate::engine::combat::{poison_hit, tap_sick};
use crate::engine::mana::{can_pay, can_pay_spell, cost_of, pay};
use crate::engine::stack::{abilities_answered, ability_run, drop_held, hold_ability, settle_held, trigger_window};
use crate::engine::values::{cmd_dmg_by, epow, hand_proper, shielded};
use crate::engine::zones::die;
use crate::flow::Res;
use crate::hooks::{Action, Event, Registry, Src, TrigAct, Trigger};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, StackItem, StackKind, Val};

pub const WEAPONRY: &str = "Thran Weaponry";
pub const GALVANIC: &str = "Galvanic Key";
pub const VOLTAIC: &str = "Voltaic Key";
const KARN: &str = "Karn, Legacy Reforged";

/// the generic mana of each ability
const ACTIVATE: u32 = 2;
const ECHO: u32 = 4;
pub const VOLTAIC_COST: u32 = 1;
pub const GALVANIC_COST: u32 = 3;

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn named(g: &Game, m: PermId, name: &str) -> bool {
    g.perm(m).name == name
}

/// can p's permanent `m` pay its {T} cost and be activated now: it is on the battlefield, p's, untapped, has its
/// abilities, is not summoning sick (an artifact animated this turn) and no lock (Pithing Needle ...) stops it
pub fn ready(g: &Game, p: PlayerId, m: PermId) -> bool {
    live(g, m)
        && g.perm(m).owner == p
        && !g.perm(m).tapped
        && !g.perm(m).neutered
        && !tap_sick(g, m)
        && !crate::cardcode::ability_locked(g, m, p)
}

// ================================================================== the pump
/// how many activations of Weaponry `m` have resolved while it stayed tapped
pub fn pump_count(g: &Game, m: PermId) -> i64 {
    g.perm(m).data.int(DataKey::Pump)
}

/// `m` untapped: every pump of Thran Weaponry ends ("for as long as it remains tapped"). Called wherever the engine or a
/// card untaps a permanent that may be Weaponry
pub fn untapped(g: &mut Game, m: PermId) {
    if g.perm_mut(m).data.remove(DataKey::Pump).is_some() {
        g.bf_ver += 1;
    }
}

/// the effect of one resolving activation: +2/+2 to every creature while Weaponry stays tapped. False (and nothing)
/// when it is untapped, gone or phased out as the activation resolves
pub fn resolve_pump(g: &mut Game, w: PermId) -> bool {
    if !live(g, w) || !g.perm(w).tapped {
        crate::glog!(g, "    Thran Weaponry's ability does nothing (it is not tapped)");
        return false;
    }
    let n = pump_count(g, w) + 1;
    g.perm_mut(w).data.set(DataKey::Pump, Val::Int(n));
    g.pump_live = true;
    g.selfpt = true;
    g.bf_ver += 1;
    crate::glog!(g, "    Thran Weaponry: all creatures get +2/+2 while it stays tapped (+{0}/+{0} in all)", 2 * n);
    true
}

/// `creature_pt`: +2/+2 for each resolved activation of a Weaponry that is still tapped, on any player's side
fn weaponry_pt(g: &Game, _m: PermId) -> (i32, i32) {
    if !g.pump_live {
        return (0, 0);
    }
    let mut n: i64 = 0;
    for q in &g.players {
        for &x in &q.perms {
            let y = g.perm(x);
            if y.on_bf && !y.phased && y.tapped {
                n += y.data.int(DataKey::Pump);
            }
        }
    }
    let k = (2 * n).clamp(0, 1 << 20) as i32;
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

/// the Keys on p's battlefield that are untapped: held tapped while the AI pays for something else
fn keys_on_bf(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| live(g, m) && (named(g, m, VOLTAIC) || named(g, m, GALVANIC)))
        .collect()
}

/// tap the untapped ones of `keys` so the mana engine cannot spend them as mana sources; the ones tapped are returned
fn hold_down(g: &mut Game, keys: &[PermId]) -> Vec<PermId> {
    let held: Vec<PermId> = keys.iter().copied().filter(|&k| !g.perm(k).tapped).collect();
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

fn payable(g: &mut Game, p: PlayerId, n: u32, keys: &[PermId]) -> bool {
    let held = hold_down(g, keys);
    let ok = can_pay(g, p, n, "", false);
    release(g, held);
    ok
}

fn pay_guarded(g: &mut Game, p: PlayerId, n: u32, keys: &[PermId]) -> Res<bool> {
    let held = hold_down(g, keys);
    let ok = if can_pay(g, p, n, "", false) { pay(g, p, n, "", false) } else { Ok(false) };
    release(g, held);
    ok
}

/// Echo {4}: at p's first upkeep after Weaponry came under their control. A person is asked; the AI pays when it holds an
/// untapper and Karn is out (and has the {4}, Karn's mana included)
fn echo_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner || !live(g, src) || g.perm(src).data.get(DataKey::Echo) == Some(&Val::Str("done")) {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "echo {4}: sacrifice it unless you pay", Some(3.0))? {
        g.perm_mut(src).data.set(DataKey::Echo, Val::Str("done"));
        return Ok(());
    }
    g.perm_mut(src).data.set(DataKey::Echo, Val::Str("done"));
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
        let keys = keys_on_bf(g, p);
        holds_untapper(g, p) && karn_out(g, p) && pay_guarded(g, p, ECHO, &keys)?
    };
    if pays {
        crate::glog!(g, "    {} pays {{4}} for Thran Weaponry's echo", name);
    } else if live(g, src) {
        crate::glog!(g, "    {} doesn't pay Thran Weaponry's echo", name);
        die(g, src, "sac")?;
    }
    Ok(())
}

/// the untap step (p's): a person may choose not to untap Thran Weaponry; the AI always untaps it
pub fn stays_tapped(g: &mut Game, p: PlayerId, m: PermId) -> Res<bool> {
    if !named(g, m, WEAPONRY) || !g.perm(m).tapped || !crate::human::is_human(g, p) {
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

// ================================================================== a person's priority on their own activation
/// the person's own Weaponry activation is on top of the stack and they can still act on it: a ready Key (in response it
/// untaps Weaponry) or Weaponry itself untapped again (it can be activated once more): they get priority on it whatever
/// their auto-pass setting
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
                        .any(|&k| (named(g, k, VOLTAIC) || named(g, k, GALVANIC)) && ready(g, q, k)))
        })
}

/// Galvanic Key has flash: the AI casts it in the end-of-turn window before its own turn (`brain::end_of_turn_window`)
pub fn flash_eot(g: &Game, c: CardId) -> bool {
    &*g.db.get(c).name == GALVANIC
}

// ================================================================== the AI's loop
/// one untap of Weaponry: a ready Key on the battlefield (and what its untap costs), or the Galvanic Key in hand (cast
/// with flash first: its cost and {3})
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

fn untappers(g: &Game, p: PlayerId) -> Vec<Ut> {
    let mut out = vec![];
    for &m in &g.player(p).perms {
        if !ready(g, p, m) {
            continue;
        }
        if named(g, m, VOLTAIC) {
            out.push(Ut::Key(m, VOLTAIC_COST));
        } else if named(g, m, GALVANIC) {
            out.push(Ut::Key(m, GALVANIC_COST));
        }
    }
    if let Some(c) = hand_proper(g, p).into_iter().find(|&c| &*g.db.get(c).name == GALVANIC) {
        let (gn, pips) = cost_of(g, p, c);
        if can_pay_spell(g, p, c, gn, &pips, false)
            && (!g.cast_checks() || crate::engine::cast::castable(g, p, c, "hand"))
        {
            out.push(Ut::Hand(c, gn + pips.chars().count() as u32 + GALVANIC_COST));
        }
    }
    out.sort_by_key(|u| u.cost()); // the cheap Voltaic Key first
    out
}

/// the combat damage `a` deals to a player with `extra` more power, plain damage only (an infect or toxic attacker is not
/// counted: the AI wants the sure kill)
fn damage(g: &Game, a: PermId, extra: i32) -> i32 {
    if poison_hit(g, a) > 0 {
        return 0;
    }
    (epow(g, a) + extra).max(0).saturating_mul(if crate::engine::combat::double_strike(g, a) { 2 } else { 1 })
}

/// do the unblocked attackers `free` kill `d` if each has `extra` more power: their damage reaches d's life, or the
/// commander among them reaches 21 commander damage
fn lethal_with(g: &Game, p: PlayerId, d: PlayerId, free: &[PermId], extra: i32) -> bool {
    if shielded(g, d) || g.player(d).life_locked {
        return false;
    }
    let total: i32 = free.iter().map(|&a| damage(g, a, extra)).fold(0, i32::saturating_add);
    total >= g.player(d).life
        || free.iter().any(|&a| g.perm(a).is_cmd && cmd_dmg_by(g, d, p, a).saturating_add(damage(g, a, extra)) >= 21)
}

/// the number of activations that kill `d` and the untaps they need, the cheapest that does, if the mana pays for it
fn plan(g: &mut Game, p: PlayerId, d: PlayerId, free: &[PermId]) -> Option<(u32, Vec<Ut>)> {
    let ups = untappers(g, p);
    let keys: Vec<PermId> = ups.iter().filter_map(|u| if let Ut::Key(m, _) = u { Some(*m) } else { None }).collect();
    let mut cost = ACTIVATE;
    for k in 0..=ups.len() {
        if k > 0 {
            cost += ACTIVATE + ups[k - 1].cost();
        }
        let n = 1 + k as u32;
        if lethal_with(g, p, d, free, 2 * n as i32) {
            return payable(g, p, cost, &keys).then(|| (n, ups[..k].to_vec()));
        }
    }
    None
}

/// Weaponry `w` is untapped in response to the activation just put on the stack, with `u`. True if it untapped
fn use_untapper(g: &mut Game, p: PlayerId, w: PermId, u: Ut, keys: &[PermId]) -> Res<bool> {
    let k = match u {
        Ut::Key(k, _) => k,
        Ut::Hand(c, _) => {
            // the Galvanic Key is cast with flash first (the table may counter it)
            if !crate::ai::act::perform(g, p, &Action::Cast { card: c, zone: None })? {
                return Ok(false);
            }
            match g.player(p).perms.iter().copied().find(|&m| named(g, m, GALVANIC) && ready(g, p, m)) {
                Some(k) => k,
                None => return Ok(false),
            }
        }
    };
    let cost = if named(g, k, VOLTAIC) { VOLTAIC_COST } else { GALVANIC_COST };
    if !ready(g, p, k) || !pay_guarded(g, p, cost, keys)? {
        return Ok(false);
    }
    g.perm_mut(k).tapped = true; // the cost
    crate::glog!(g, "  {} activates {}: untap Thran Weaponry", g.player(p).name, g.perm(k).name);
    ability_run(g, p, Some(k), None, "untap Thran Weaponry", Some(4.0), Some(w), |g| {
        if live(g, w) && g.perm(w).tapped {
            g.perm_mut(w).tapped = false;
            untapped(g, w);
            crate::glog!(g, "    Thran Weaponry untaps");
        }
        Ok(())
    })?;
    Ok(live(g, w) && !g.perm(w).tapped)
}

/// p's AI, once blocks are declared: pump with Thran Weaponry when the unblocked damage then kills `d` (see the module
/// doc). Everything is checked again as it goes; a loop cut short (a Key countered, Weaponry removed) resolves what is on
/// the stack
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
    let free: Vec<PermId> = atk
        .iter()
        .copied()
        .filter(|&a| {
            live(g, a)
                && g.perm(a).owner == p
                && !assign.iter().any(|x| x.0 == a)
                && !to_walker.iter().any(|x| x.0 == a)
        })
        .collect();
    if free.is_empty() || lethal_with(g, p, d, &free, 0) {
        return Ok(()); // nothing to push through, or already lethal
    }
    let Some((n, ups)) = plan(g, p, d, &free) else { return Ok(()) };
    crate::glog!(
        g,
        "    {} uses Thran Weaponry for lethal: {} activation{} (+{}/+{})",
        g.player(p).name,
        n,
        if n == 1 { "" } else { "s" },
        2 * n,
        2 * n
    );
    let keys = keys_on_bf(g, p);
    let answered = abilities_answered(g, Some(p));
    let mut held: Vec<Option<u32>> = vec![];
    let r = (|| -> Res {
        for i in 0..n as usize {
            if !ready(g, p, w) || !pay_guarded(g, p, ACTIVATE, &keys)? {
                break;
            }
            g.perm_mut(w).tapped = true; // the cost
            untapped(g, w); // it was untapped: a pump left from before has ended
            crate::glog!(g, "  {} activates Thran Weaponry", g.player(p).name);
            held.push(if answered {
                Some(hold_ability(g, p, w, "all creatures get +2/+2 while it stays tapped", 7.0))
            } else {
                None
            });
            if let Some(&u) = ups.get(i)
                && !use_untapper(g, p, w, u, &keys)?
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
    r
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, WEAPONRY)?;
    c.as_enters = Some(weaponry_enters);
    c.upkeep = Some(echo_upkeep);
    r.creature_pt.push(weaponry_pt);
    Ok(())
}
