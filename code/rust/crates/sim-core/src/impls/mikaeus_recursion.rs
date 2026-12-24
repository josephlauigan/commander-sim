//! The Mikaeus deck's two recursion cards, Recurring Nightmare and Feign Death. Every AI number here is a PROVISIONAL
//! named constant: no sim has tuned it (JD 2026-12-11: no sims for the new decks until they are modelled).
//!
//! - **Recurring Nightmare** ({2}{B} enchantment, banned in Commander; the deck plays it by house rule): "Sacrifice a
//!   creature, Return this enchantment to its owner's hand: Return target creature card from your graveyard to the
//!   battlefield. Activate only as a sorcery."
//!   - **The order is CR 602.2:** the target is chosen first (601.2c), then the costs are paid (601.2h). When the target
//!     is chosen the creature to be sacrificed is still on the battlefield, so it is not a creature card in the
//!     graveyard and can never be the target. One creature cannot return itself; the loop in JD's guide (Rule 0, loop 3)
//!     alternates two. `nightmare_targets` is read before any cost is paid.
//!   - The costs are the bounce to the OWNER's hand (a borrowed Nightmare goes home) and then the sacrifice. The
//!     sacrifice's own triggers (undying, Pawn of Ulamog's Spawn, Blood Artist) resolve inside `die`, before the ability
//!     resolves: the same outcome as their being put on the stack above it.
//!   - The ability goes on the stack with the card in the hand as its source. An answer (a Stifle-type counter, graveyard
//!     hate on the target) leaves the costs paid and nothing returned (CR 608.2b).
//!   - A person activates it from the permanent's abilities (`human::abilities::nightmare`); the AI uses it as an option
//!     (`nightmare_options`, at most `NIGHTMARE_AI_PER_TURN` times a turn) and as the catalogue line of loop 3
//!     (`impls::mikaeus_trisk`).
//! - **Feign Death** ({B} instant): "Until end of turn, target creature gains 'When this creature dies, return it to the
//!   battlefield tapped under its owner's control with a +1/+1 counter on it.'" The grant is `FEIGN_KW` in the
//!   permanent's until-end-of-turn keywords; `sheoldred::returns_when_dies` (called by `zones::die_rest`) hands it to
//!   `feign_returns`. A person chooses the creature (`human::cards::cast_target`); the AI answers removal and wipes
//!   (`feign_protect`, `feign_wipe`, called from `ai::decks`).

use crate::cards::CardDb;
use crate::engine::cast::{cast_card, castable};
use crate::engine::mana::{can_pay_spell, cost_of, pay_spell};
use crate::engine::repl;
use crate::engine::stack::{ability_window_card, trigger_window};
use crate::engine::tutors::card_worth;
use crate::engine::values::{has, indestructible, no_sac, pval};
use crate::engine::zones::{Enter, bounce, die, enter, returns_left};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::partials::{pack, remove_card, unpack};
use crate::state::{Ctx, Game, Perm, Step as TurnStep};
use crate::sym::Sym;
use crate::tag::Tag;

pub const NIGHTMARE: &str = "Recurring Nightmare";
pub const FEIGN: &str = "Feign Death";
/// until end of turn, read by `sheoldred::returns_when_dies`: "when this creature dies, return it tapped with a +1/+1
/// counter on it"
pub const FEIGN_KW: &str = "ret_dies_feign";
/// one key for each Feign Death on the creature: every cast grants its own triggered ability (CR 113.2c), but a grant
/// is stored as a set of keys, so a second one needs a key of its own. More than this many on one creature in one turn
/// are not told apart (proposed limit M1-L11).
const FEIGN_KWS: [&str; 4] = [FEIGN_KW, "ret_dies_feign2", "ret_dies_feign3", "ret_dies_feign4"];

// ------------------------------------------------------------------ the AI's numbers (all PROVISIONAL)
/// a returned creature card is worth its `card_worth` over this (the Birthing Pod scale)
const NIGHTMARE_WORTH_DIV: f64 = 10.0;
/// a death is worth this share of `common::death_value` (drains, draws and edicts the deaths feed)
const NIGHTMARE_DEATH_W: f64 = 0.5;
/// the {2}{B} to cast the Nightmare again
const NIGHTMARE_TEMPO_COST: f64 = 1.0;
/// the AI activates only for at least this much gain
const NIGHTMARE_MIN_GAIN: f64 = 1.0;
/// the option's utility is this plus the gain (the Birthing Pod pattern)
const NIGHTMARE_BASE_UTIL: f64 = 1.5;
/// cast priority of the card in hand when it has a line, and when it has none (it is safest in the hand)
const NIGHTMARE_PRIO_READY: i32 = 60;
const NIGHTMARE_PRIO_HOLD: i32 = 0;
/// value activations a turn (the anti-oscillation guard: sacrificing Priest for X and X for Priest, and so on)
const NIGHTMARE_AI_PER_TURN: i64 = 1;
const NIGHTMARE_FLAG: &str = "nightmare_ai";
/// the AI protects a creature worth at least this much with Feign Death (a commander always)
const FEIGN_PROTECT_MIN_VALUE: f64 = 3.0;
/// the AI's answer when its commander would die with Feign Death on it: leave it in the graveyard so it returns (CR
/// 903.9a); the person is asked
const FEIGN_CMD_STAY: bool = true;
/// the AI does not cast Feign Death on a creature that undying brings back anyway
const FEIGN_SKIP_IF_UNDYING: bool = true;
/// the AI's Feign Death only protects creatures it owns and controls
const FEIGN_OWN_ONLY: bool = true;

fn live(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased
}

fn pname(g: &Game, p: PlayerId) -> Sym {
    g.player(p).name
}

fn cname(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

// ================================================================== Recurring Nightmare
/// the creature cards in p's graveyard now: the legal targets, read BEFORE any cost is paid
pub fn nightmare_targets(g: &Game, p: PlayerId) -> Vec<CardId> {
    g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).creature).collect()
}

/// the creatures p controls that can be sacrificed (on the battlefield, not phased out, not `no_sac`); tokens and the
/// commander included
pub fn nightmare_fodder(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.creature_field(p).copied().filter(|&m| live(g, m) && g.is_creature(m) && !no_sac(g, m)).collect()
}

/// "Activate only as a sorcery" (the same test as `human::legal::sorcery_timing`), the Nightmare on the battlefield
/// under p, not phased out, and not locked (Pithing Needle, Arrest, Grand Abolisher...)
pub fn nightmare_can_activate(g: &Game, p: PlayerId, src: PermId) -> bool {
    let x = g.perm(src);
    g.active == Some(p)
        && matches!(g.step, TurnStep::Main1 | TurnStep::Main2)
        && g.responding == 0
        && x.on_bf
        && !x.phased
        && x.owner == p
        && x.ability_cd().is_some_and(|c| &*g.db.get(c).name == NIGHTMARE)
        && !crate::cardcode::ability_locked(g, src, p)
}

/// the costs, in this order: return `src` to its OWNER's hand, then sacrifice `fodder`. False (nothing paid) if `src` is
/// not p's Nightmare on the battlefield or `fodder` can't be sacrificed.
pub fn nightmare_pay(g: &mut Game, p: PlayerId, src: PermId, fodder: PermId) -> Res<bool> {
    if src == fodder || !live(g, src) || g.perm(src).owner != p || !nightmare_fodder(g, p).contains(&fodder) {
        return Ok(false);
    }
    bounce(g, src)?;
    if g.perm(fodder).on_bf {
        die(g, fodder, "sac")?;
    }
    Ok(true)
}

/// the effect: if `target` is still in p's graveyard (CR 608.2b) it enters under p's control; a commander card keeps
/// being the commander. None if it fizzled.
pub fn nightmare_resolve(g: &mut Game, p: PlayerId, target: CardId) -> Res<Option<PermId>> {
    if !g.player(p).alive || !remove_card(&mut g.player_mut(p).gy, target) {
        crate::glog!(g, "    Recurring Nightmare: {} is no longer in the graveyard", cname(g, target));
        return Ok(None);
    }
    let is_cmd = g.player(p).is_commander(target);
    let m = enter(g, p, target, Enter::default())?;
    if is_cmd {
        g.perm_mut(m).is_cmd = true;
    }
    g.player_mut(p).stat("nightmare_returns", 1);
    crate::glog!(g, "    {} returns to the battlefield (Recurring Nightmare)", cname(g, target));
    Ok(Some(m))
}

/// the AI's and the catalogue's activation: pay, then the ability on the stack (the card is in the hand by now), then
/// the opponents' graveyard-hate answer, then resolve. True if the target entered.
pub fn nightmare_activate(g: &mut Game, p: PlayerId, src: PermId, target: CardId, fodder: PermId) -> Res<bool> {
    let Some(nm) = g.perm(src).cd else { return Ok(false) };
    if !g.player(p).gy.contains(&target) || !nightmare_pay(g, p, src, fodder)? {
        return Ok(false);
    }
    crate::glog!(
        g,
        "  {} activates Recurring Nightmare: sacrifices {} for {}",
        pname(g, p),
        g.perm(fodder).name,
        cname(g, target)
    );
    let label = format!("Recurring Nightmare: return {}", cname(g, target));
    if g.over {
        return Ok(false);
    }
    if !ability_window_card(g, p, nm, &label, Some(6.0), None)? {
        crate::glog!(g, "    ...the ability is countered; the costs stay paid");
        return Ok(false);
    }
    let value = crate::ai::reanimate::bval(g, p, target);
    if !g.hooks.is_empty() && crate::impls::common::gy_response(g, p, value, p)? {
        crate::glog!(g, "    ...the graveyard is exiled in response; the costs stay paid");
        return Ok(false);
    }
    Ok(nightmare_resolve(g, p, target)?.is_some())
}

/// Mikaeus's undying (or the card's own) brings back f, so losing it costs nothing: p's Mikaeus is out, f is a nontoken
/// non-Human with no +1/+1 counter that p owns, and the AI's undying rule (`!undying`) allows it. Used for both
/// Recurring Nightmare's fodder and Feign Death's targets (`FEIGN_SKIP_IF_UNDYING`).
fn undying_covers(g: &Game, p: PlayerId, f: PermId) -> bool {
    let x = g.perm(f);
    let Some(cd) = x.cd else { return false };
    let d = g.db.get(cd);
    if x.token || !d.creature || x.plus > 0 || x.orig != p {
        return false;
    }
    let mikaeus = has(g, p, Tag::Mikaeus)
        && !d.tag(Tag::Human)
        && !d.tag(Tag::Mikaeus)
        && (crate::human::is_human(g, p) || !x.undying);
    mikaeus || !x.neutered && d.has_kw("undying") && !g.player(p).is_commander(x.real_card())
}

/// the best (gain, target, fodder), where the gain is at least `NIGHTMARE_MIN_GAIN`
fn nightmare_best(g: &Game, p: PlayerId) -> Option<(f64, CardId, PermId)> {
    let targets = nightmare_targets(g, p);
    if targets.is_empty() {
        return None;
    }
    let mut best: Option<(f64, CardId, PermId)> = None;
    for f in nightmare_fodder(g, p) {
        let loss = if undying_covers(g, p, f) { 0.0 } else { pval(g, f) };
        let death = NIGHTMARE_DEATH_W * crate::impls::common::death_value(g, p, Some(f));
        for &t in &targets {
            if g.perm(f).cd == Some(t) {
                continue; // (it can't be: the target is a card in the graveyard)
            }
            let gain = card_worth(g, p, t, false) / NIGHTMARE_WORTH_DIV - loss + death - NIGHTMARE_TEMPO_COST;
            if gain >= NIGHTMARE_MIN_GAIN && best.is_none_or(|b| gain > b.0) {
                best = Some((gain, t, f));
            }
        }
    }
    best
}

fn nightmare_used(g: &Game, p: PlayerId) -> bool {
    NIGHTMARE_AI_PER_TURN <= 0 || g.player(p).flag_turn.get(NIGHTMARE_FLAG) == Some(&g.turn_stamp())
}

/// the AI's value activation: one option, nothing for a person (they activate it from its abilities, D6)
fn nightmare_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || crate::human::is_human(g, p) || !nightmare_can_activate(g, p, src) || nightmare_used(g, p) {
        return Ok(vec![]);
    }
    let Some((gain, t, f)) = nightmare_best(g, p) else { return Ok(vec![]) };
    let label = format!("Recurring Nightmare: sac {} -> {}", g.perm(f).name, cname(g, t));
    Ok(vec![Opt {
        utility: NIGHTMARE_BASE_UTIL + gain,
        label,
        act: Some(Action::Ability { src, f: nightmare_go, arg: pack(f.0, t.0 as u32) }),
    }])
}

fn nightmare_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let (f, t) = unpack(arg);
    let (f, t) = (PermId(f), CardId(t as u16));
    if !nightmare_can_activate(g, p, src)
        || nightmare_used(g, p)
        || !g.player(p).gy.contains(&t)
        || !nightmare_fodder(g, p).contains(&f)
    {
        return Ok(false);
    }
    let stamp = g.turn_stamp();
    g.player_mut(p).flag_turn.insert(NIGHTMARE_FLAG, stamp);
    nightmare_activate(g, p, src, t, f)?;
    Ok(true)
}

/// the card in the hand: cast it when it has a line (a creature card worth the sacrifice), else hold it
fn nightmare_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if !nightmare_used(g, p) && nightmare_best(g, p).is_some() { NIGHTMARE_PRIO_READY } else { NIGHTMARE_PRIO_HOLD }
}

// ================================================================== Feign Death
/// Oracle: until end of turn, target creature gains "When this creature dies, return it to the battlefield tapped under
/// its owner's control with a +1/+1 counter on it." Grants `FEIGN_KW` on the target if it is still a creature on the
/// battlefield (it fizzles otherwise).
fn feign_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    if let Some(t) = ctx.target.filter(|&t| live(g, t) && g.is_creature(t))
        && crate::engine::ward::pay_ward(g, p, t)?
        && live(g, t)
    {
        let have = g.perm(t).eot_kw.clone();
        let key = FEIGN_KWS.iter().copied().find(|k| !have.contains(k)).unwrap_or(FEIGN_KW);
        super::sheoldred::grant_eot(g, t, key);
        crate::glog!(g, "    Feign Death on {}", g.perm(t).name);
    }
    Ok("gy")
}

/// the granted trigger, called first thing in `sheoldred::returns_when_dies`: `x` is the permanent as it died. True if it
/// returned. Each Feign Death on the creature is its own trigger: the table may answer one and the next still returns it.
pub fn feign_returns(g: &mut Game, x: &Perm, _cause: Sym) -> Res<bool> {
    // the card that returns is the physical one: a clone that copied something comes back as the clone card (CR 707.8)
    let Some(cd) = x.phys.or(x.cd) else { return Ok(false) };
    if x.token || repl::no_graveyard(g, x.orig) || !g.player(x.orig).alive {
        return Ok(false);
    }
    // the trigger belongs to whoever controlled the creature as it died; it can be answered like any trigger
    let grants = FEIGN_KWS.iter().filter(|k| x.eot_kw.contains(k)).count();
    let mut resolved = false;
    for _ in 0..grants {
        if trigger_window(g, x.owner, Some(x.id), "Feign Death: return it tapped with a +1/+1 counter", Some(6.0))? {
            resolved = true;
            break; // the card is back: the others find nothing to return
        }
    }
    if !resolved {
        return Ok(false);
    }
    // a commander is still on its way to the graveyard: its owner chooses between leaving it there for the return and the
    // command zone (CR 903.9a)
    if x.is_cmd {
        let stay = if crate::human::is_human(g, x.orig) {
            let prompt = format!(
                "Feign Death: leave {} in the graveyard so it returns tapped with a +1/+1 counter? (No: it goes to the command zone.)",
                x.name
            );
            crate::human::choices::yes_no(g, x.orig, &prompt)?
        } else {
            FEIGN_CMD_STAY
        };
        if !stay {
            return Ok(false);
        }
    }
    if !returns_left(g, cd) {
        return Ok(false);
    }
    // not an undying return: the AI's "undie once" rule does not see it (`undying` stays false)
    let n = enter_tapped(g, x.orig, cd, Enter { plus: 1, ..Enter::default() })?;
    g.perm_mut(n).is_cmd = x.is_cmd;
    g.player_mut(x.orig).stat("feign_return", 1);
    crate::glog!(g, "    {} returns to the battlefield tapped with a +1/+1 counter (Feign Death)", x.name);
    Ok(true)
}

/// `enter`, with the permanent already tapped when its enters triggers look at it ("return it tapped": a replacement,
/// CR 614.1c). `zones::enter` has no tapped flag, but it asks every hooked permanent's `enters_tapped` replacement
/// before any enters trigger, so a stand-in Feign Death permanent, on the battlefield only for this call, answers it for
/// the card that is coming back (`feign_enters_tapped`).
fn enter_tapped(g: &mut Game, p: PlayerId, cd: CardId, how: Enter) -> Res<PermId> {
    let Some(feign) = g.db.id(FEIGN) else { return enter(g, p, cd, how) };
    let stand_in = g.new_perm(p, Some(feign), "Token", 0, 0);
    let s = g.perm_mut(stand_in);
    s.phys = Some(cd); // the card it vouches for
    s.on_bf = true;
    g.hooks.push(stand_in);
    let r = enter(g, p, cd, how);
    g.hooks.retain(|&h| h != stand_in);
    g.perm_mut(stand_in).on_bf = false;
    let n = r?;
    g.perm_mut(n).tapped = true; // (a no-op, unless a trigger of its own untapped it: it entered tapped all the same)
    Ok(n)
}

/// the `enters_tapped` replacement of the stand-in permanent `enter_tapped` makes: only the card it vouches for
fn feign_enters_tapped(g: &Game, src: Src, _p: PlayerId, m: Option<PermId>) -> bool {
    let Some(m) = m.filter(|&m| m != src) else { return false };
    let y = g.perm(m);
    !y.token && g.perm(src).phys.is_some() && y.phys.or(y.cd) == g.perm(src).phys
}

fn held(g: &Game, p: PlayerId) -> Option<CardId> {
    g.player(p).hand.iter().copied().find(|&c| &*g.db.get(c).name == FEIGN)
}

/// can the AI usefully cast Feign Death on m now (without the cost): its own nontoken creature with no grant yet, not
/// already covered by undying
fn feign_target_ok(g: &Game, p: PlayerId, m: PermId) -> bool {
    let x = g.perm(m);
    live(g, m)
        && g.is_creature(m)
        && !x.token
        && x.cd.is_some()
        && (!FEIGN_OWN_ONLY || x.orig == p && x.owner == p)
        && !x.eot_kw.contains(&FEIGN_KW)
        && !(FEIGN_SKIP_IF_UNDYING && undying_covers(g, p, m))
        && !(x.orig == p && x.plus >= 0 && x.ability_cd().is_some_and(|c| g.db.get(c).has_kw("persist"))) // persist returns it first
        && !crate::engine::values::untargetable(g, m)
}

/// {B} Feign Death on m: paid and cast through the normal counter window. The result of the cast.
fn feign_cast(g: &mut Game, p: PlayerId, c: CardId, m: PermId) -> Res<bool> {
    // the price with every tax and reduction (Thalia's {1} on a noncreature spell), not the printed {B}
    let (generic, pips) = cost_of(g, p, c);
    if !castable(g, p, c, "hand")
        || !can_pay_spell(g, p, c, generic, &pips, false)
        || !pay_spell(g, p, c, generic, &pips, false)?
    {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx { target: Some(m), ..Ctx::default() })
}

/// the AI in response to destroy / damage / -X/-X removal or an edict aimed at its creature m: Feign Death on it. The
/// removal still resolves; the creature comes back tapped with a counter. True when it was cast ("not prevented").
pub fn feign_protect(g: &mut Game, p: PlayerId, m: PermId, kind: Sym) -> Res<bool> {
    let Some(c) = held(g, p) else { return Ok(false) };
    if !(kind == "destroy" || kind.starts_with("dmg") || kind.starts_with("shrink") || kind == "sac" || kind == "edict")
        || !feign_target_ok(g, p, m)
        || indestructible(g, m) && kind == "destroy"
        || !(g.perm(m).is_cmd || pval(g, m) >= FEIGN_PROTECT_MIN_VALUE)
    {
        return Ok(false);
    }
    feign_cast(g, p, c, m)
}

/// the AI in response to a destroy or damage wipe: Feign Death on its commander, else its most valuable nontoken
/// creature that undying won't bring back and the wipe will kill
pub fn feign_wipe(g: &mut Game, q: PlayerId, kind: Sym, _caster: PlayerId) -> Res {
    let Some(c) = held(g, q) else { return Ok(()) };
    if !(kind == "destroy" || kind.starts_with("dmg")) {
        return Ok(());
    }
    let cands: Vec<PermId> = g
        .creature_field(q)
        .copied()
        .filter(|&m| feign_target_ok(g, q, m) && !(indestructible(g, m) && kind == "destroy"))
        .collect();
    let pick = cands
        .iter()
        .copied()
        .find(|&m| g.perm(m).is_cmd)
        .or_else(|| cands.iter().copied().max_by(|&a, &b| pval(g, a).total_cmp(&pval(g, b))));
    if let Some(m) = pick.filter(|&m| g.perm(m).is_cmd || pval(g, m) >= FEIGN_PROTECT_MIN_VALUE) {
        feign_cast(g, q, c, m)?;
    }
    Ok(())
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, NIGHTMARE)?;
    c.options = Some(nightmare_options);
    c.prio = Some(nightmare_prio);
    let c = r.card(db, FEIGN)?;
    c.resolve = Some(feign_resolve);
    c.prio = Some(|_, _, _| 0); // a response only (`feign_protect`, `feign_wipe`)
    c.enters_tapped = Some(feign_enters_tapped); // only ever on the stand-in permanent of `enter_tapped`
    Ok(())
}
