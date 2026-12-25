//! Python's `cards/impl/marchesa.py`: card rules first written for the Marchesa deck (removed 2026-10-07), kept for
//! the cards other lists still run: Marchesa, the Black Rose (a legends list's 99), Coalition Relic, Notion Thief's flash,
//! Hellkite Tyrant's alternate win, Accursed Marauder, and the shared helpers other modules use (best_steal and steal,
//! card_etb_value). Deep Analysis, Last Gasp and Tezzeret's Gambit are tags only (data/cards.json).
//! Tombstone Stairwell (2026-12-01): the Marchesa deck's World enchantment, with its AI rules (see the section below).

use super::common;
use super::partials::{at_once, remove_card};
use crate::cards::{CardDb, Colors, Types};
use crate::engine::cast::cast_card;
use crate::engine::life::check_state;
use crate::engine::mana::{can_pay, can_pay_spell, pay, pay_spell};
use crate::engine::pool::Kind;
use crate::engine::removal::legal_targets;
use crate::engine::repl;
use crate::engine::stack::{ability_window, trigger_window};
use crate::engine::values::{has, indestructible, no_sac, pval};
use crate::engine::zones::{Enter, Tokens, die, enter, make_tokens, max_by, min_by, sac_worth};
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt, Registry, Src};
use crate::human::{choices, human_of};
use crate::ids::{CardId, PermId, PlayerId};
use crate::pysum::PySum;
use crate::state::{Ctx, DataKey, Game, Val};
use crate::sym::intern;
use crate::tag::Tag;

pub const MARCHESA: &str = "Marchesa, the Black Rose";

/// marchesa.marchesa_out: p controls Marchesa
fn marchesa_out(g: &Game, p: PlayerId) -> bool {
    has(g, p, Tag::Marchesa)
}

// ================================================================== Marchesa, the Black Rose
/// dethrone, and other creatures you control have dethrone; a creature you control with a +1/+1 counter that dies (a
/// stolen one too, and those dying in the same wipe as Marchesa) returns under your control at the beginning of the
/// next end step if the card stays in the graveyard. The engine starts checking deaths for her
/// trigger once she has entered.
fn marchesa_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        g.marchesa_on = true;
    }
    Ok(())
}

/// marchesa.marchesa_dies: creature m that p controlled died: Marchesa's trigger when p controls her, when she is the
/// creature, or when she died in the same event (a wipe: her ability looks back in time)
pub fn marchesa_dies(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    let x = g.perm(m);
    let Some(mcd) = x.cd else { return Ok(()) };
    let is_m = x.ability_cd().is_some_and(|c| g.db.get(c).tag(Tag::Marchesa));
    let batch = g.cur_batch;
    if is_m && batch.is_some() {
        g.player_mut(p).marchesa_batch = batch;
    }
    let x = g.perm(m);
    if x.plus <= 0 {
        return Ok(());
    }
    if !(is_m || marchesa_out(g, p) || (batch.is_some() && g.player(p).marchesa_batch == batch)) {
        return Ok(());
    }
    let cd = x.phys.unwrap_or(mcd);
    let owner = x.orig;
    g.marchesa_due.push((p, cd, owner));
    crate::glog!(g, "    Marchesa: {} returns at the beginning of the next end step", g.db.get(cd).name);
    Ok(())
}

/// marchesa.marchesa_return: at the beginning of the end step, the cards Marchesa's triggers are waiting on come back
/// (if still there)
pub fn marchesa_return(g: &mut Game) -> Res {
    let mut due = std::mem::take(&mut g.marchesa_due);
    // each return is its own delayed trigger and its controller orders them: a Liliana the Repentant comes first, so she
    // sees the creatures that come back after her (a stable sort: the rest keep their order)
    due.sort_by_key(|&(_, cd, _)| &*g.db.get(cd).name != "Liliana the Repentant");
    for (p, cd, owner) in due {
        if g.over || !g.player(p).alive {
            continue;
        }
        let is_cmd = g.player(owner).is_commander(cd);
        if g.player(owner).cmd_zone_of(cd) || !remove_card(&mut g.player_mut(owner).gy, cd) {
            continue; // exiled, reanimated or returned by something else meanwhile
        }
        let m = enter(g, p, cd, Enter { orig: Some(owner), ..Enter::default() })?;
        if is_cmd && owner == p {
            g.perm_mut(m).is_cmd = true;
        }
        g.player_mut(p).stat("marchesa_returns", 1);
        crate::glog!(g, "  Marchesa returns {} to the battlefield ({})", g.db.get(cd).name, g.player(p).name);
    }
    check_state(g)
}

/// marchesa.returns: m (a creature with a +1/+1 counter) comes back if it dies now
fn returns(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    let p = x.owner;
    if x.token || x.plus <= 0 || !(marchesa_out(g, p) || x.ability_cd().is_some_and(|c| g.db.get(c).tag(Tag::Marchesa)))
    {
        return false;
    }
    !repl::no_graveyard(g, p)
}

/// marchesa.marchesa_sac_worth: a creature Marchesa will return costs little to sacrifice, and re-buys what it does
/// when it enters
pub fn marchesa_sac_worth(g: &Game, m: PermId, v: f64) -> f64 {
    if !returns(g, m) {
        return v;
    }
    let x = g.perm(m);
    let auras = if g.auras.is_empty() { 0.0 } else { 0.5 * super::common::auras_on(g, m).len() as f64 };
    0.15 * v + 0.3 * x.plus as f64 + auras - card_etb_value(g, x.owner, x.phys.or(x.cd))
}

// ------------------------------------------------------------------ what re-entering is worth (sacrifice decisions)
use super::mine::ETB_VALUE;

/// marchesa.card_etb_value: what creature card c does for p when it enters the battlefield, on the board as it is now
pub fn card_etb_value(g: &Game, p: PlayerId, c: Option<CardId>) -> f64 {
    let Some(c) = c else { return 0.0 };
    let d = g.db.get(c);
    if !d.creature {
        return 0.0;
    }
    let opps: Vec<PlayerId> = g.opps(p).collect();
    match &*d.name {
        "Accursed Marauder" => {
            let n = opps
                .iter()
                .filter(|&&q| g.creature_field(q).any(|&m| g.is_creature(m) && !g.perm(m).token && !g.perm(m).phased))
                .count();
            return 1.2 * n as f64;
        }
        "Burglar Rat" => return 0.8 * opps.iter().filter(|&&q| !g.player(q).hand.is_empty()).count() as f64,
        "Deepglow Skate" => {
            let n: i32 = g.player(p).perms.iter().map(|&m| g.perm(m).plus).filter(|&x| x > 0).sum();
            return 0.5 * n as f64;
        }
        "Triskelion" => return 3.0,
        _ => {}
    }
    let mut v = ETB_VALUE.iter().filter(|(k, _)| d.tag(*k)).map(|x| x.1).psum();
    if d.tag(Tag::Draw) {
        v += 1.5 * d.tags.int(Tag::Draw).unwrap_or(0) as f64;
    }
    if g.registry.get(c).is_some_and(|i| i.live() && i.etb.is_some()) {
        v = v.max(1.5);
    }
    use crate::dsl::model::Ability;
    if d.abilities.iter().any(|a| matches!(a, Ability::Triggered { event, .. } if event == "etb")) {
        v = v.max(1.5);
    }
    v
}

// ================================================================== gaining control (Ray of Command, Abduction)
/// marchesa.best_steal: the most valuable creature p's steal spell can target
pub fn best_steal(g: &Game, p: PlayerId, spell: Option<CardId>) -> Option<PermId> {
    let tg: Vec<PermId> =
        legal_targets(g, p, "steal", "c", false, spell).into_iter().filter(|&m| !g.perm(m).phased).collect();
    max_by(&tg, |m| pval(g, m))
}

/// marchesa.steal: p gains control of m (until end of turn: untapped and hasty, back at the end step)
pub fn steal(g: &mut Game, p: PlayerId, m: PermId, until_eot: bool) -> crate::flow::Res<bool> {
    use crate::engine::control::{Duration, steal};
    steal(g, p, m, if until_eot { Duration::EndOfTurn } else { Duration::Permanent })
}

// ================================================================== Coalition Relic
/// at your end step, an untapped Relic taps for a charge counter unless held-up instants need the mana
/// A person's Relic is left to them (marchesa._you)
fn relic_charge(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let x = g.perm(src);
    if p != x.owner || x.tapped || x.phased || g.humans.get(p).is_some() {
        return Ok(());
    }
    let held: Vec<CardId> = g
        .player(p)
        .hand
        .iter()
        .copied()
        .filter(|&c| {
            let d = g.db.get(c);
            d.instant && (d.tag(Tag::Ctr) || d.tag(Tag::Rem)) && can_pay(g, p, d.generic, &d.pips, false)
        })
        .collect();
    g.perm_mut(src).tapped = true;
    if !held.is_empty()
        && !held.iter().any(|&c| {
            let d = g.db.get(c);
            can_pay(g, p, d.generic, &d.pips, false)
        })
    {
        g.perm_mut(src).tapped = false; // it would cost the held-up instant: keep it untapped
        return Ok(());
    }
    if ability_window(g, p, Some(src), "a charge counter", None, None)? {
        let n = g.perm(src).data.int(DataKey::Charge);
        g.perm_mut(src).data.set(DataKey::Charge, Val::Int(n + 1));
    }
    Ok(())
}

/// at the beginning of your precombat main phase: one mana of any colour per charge counter
fn relic_release(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let k = g.perm(src).data.int(DataKey::Charge);
    if p == g.perm(src).owner && k != 0 && trigger_window(g, p, Some(src), &format!("{k} mana of any colour"), None)? {
        let k = g.perm(src).data.int(DataKey::Charge);
        g.perm_mut(src).data.set(DataKey::Charge, Val::Int(0));
        g.player_mut(p).mana.add(Kind::Any, k.max(0) as u32);
    }
    Ok(())
}

// ================================================================== Notion Thief: flash at end of turn
fn thief_flash(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some()
        || g.active == Some(p)
        || !g.player(p).hand.contains(&c)
        || !can_pay_spell(g, p, c, 2, "UB", false)
    {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 4.0,
        label: "Notion Thief (flash)".into(),
        act: Some(Action::Plan { f: thief_go, arg: c.0 as i64 }),
    }])
}

/// marchesa.IC_cast_perm(g, p, c, 2, 'UB')
fn thief_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !can_pay_spell(g, p, c, 2, "UB", false) {
        return Ok(false);
    }
    pay_spell(g, p, c, 2, "UB", false)?;
    cast_card(g, p, c, "hand", Ctx::default())?;
    Ok(true)
}

// ================================================================== Hellkite Tyrant: twenty artifacts
/// your upkeep with twenty or more artifacts (Treasures and Clues count): you win
fn tyrant(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner || g.perm(src).phased {
        return Ok(());
    }
    let pl = g.player(p);
    let arts = pl.perms.iter().filter(|&&m| g.perm(m).cd.is_some_and(|c| g.db.get(c).types.has(Types::ARTIFACT)));
    let n = arts.count() as u32 + pl.tokens_there().total();
    if n >= 20 && trigger_window(g, p, Some(src), "win the game", Some(10.0))? {
        crate::glog!(g, "  {} controls {n} artifacts: Hellkite Tyrant wins the game", g.player(p).name);
        crate::ai::win(g, p, "alt", None)?;
    }
    Ok(())
}

// ================================================================== Accursed Marauder: each player's choice
/// enters: each player sacrifices a nontoken creature of their choice (the one cheapest to lose: Marchesa's returns)
/// A person chooses their creature.
fn marauder(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    if !trigger_window(g, o, Some(src), "each player sacrifices a creature", Some(5.0))? {
        return Ok(());
    }
    for i in 0..g.players.len() {
        let q = PlayerId(i as u8);
        if !g.player(q).alive {
            continue;
        }
        let cr: Vec<PermId> = g
            .creature_field(q)
            .copied()
            .filter(|&x| g.is_creature(x) && !g.perm(x).phased && !g.perm(x).token)
            .collect();
        if !cr.is_empty() && human_of(g, q).is_some() {
            choices::sacrifice_creature(g, q, &cr, "Accursed Marauder: sacrifice a nontoken creature")?;
        } else if let Some(x) = min_by(&cr, |x| sac_worth(g, x)) {
            die(g, x, "sac")?;
        }
    }
    Ok(())
}

// ================================================================== Tombstone Stairwell
// {2}{B}{B} World Enchantment. Cumulative upkeep {1}{B}. At the beginning of each upkeep, if it is on the battlefield,
// each player creates a 2/2 black Zombie token with haste named Tombspawn for each creature card in their graveyard.
// At the beginning of each end step and when it leaves the battlefield, destroy all tokens created with it; they can't
// be regenerated. A token's origin is `DataKey::Tombspawn` (`Val::Perm` of the Stairwell); a copy of a Tombspawn is
// not marked (the key is not copiable), so it stays.
//
// Rules slots: `upkeep` (the token trigger, then the cumulative upkeep: two stack items, tokens first), `end_step`
// and `leaves` (one batch destroy). AI slots: `prio` (the cast rule) and `pval`. The AI numbers below are
// PROVISIONAL: guesses nothing has tuned, accepted by JD as such (2026-12-01) and to be tuned from the paired run.
const STAIRWELL: &str = "Tombstone Stairwell";
/// PROVISIONAL: cast only with at least this many creature cards in your own graveyard
pub const STAIR_MIN_GY: usize = 3;
/// PROVISIONAL: cast only when one round of the engine (every upkeep) is worth at least this much
pub const STAIR_CAST_MIN: f64 = 6.0;
/// PROVISIONAL: what a free Tombspawn is worth to an outlet as fodder
pub const STAIR_FODDER: f64 = 0.3;
/// PROVISIONAL: what a point of your life is worth against the opponents' hasty Zombies
pub const STAIR_LIFE_WEIGHT: f64 = 0.5;
/// PROVISIONAL: with Propaganda out the opponents' attacks cost them: their threat is scaled by this
pub const STAIR_PROPAGANDA: f64 = 0.3;
/// PROVISIONAL: the cast priority of the Stairwell (the plan's outlets and payoffs are 60)
pub const STAIR_PRIO: i32 = 60;
/// PROVISIONAL: the cast priority when Gravecrawler (in the graveyard or out), Phyrexian Altar and a death payoff are there
/// and no other Zombie is. The current Marchesa list has no Gravecrawler (it left on 2026-12-01), so this does nothing there.
pub const STAIR_PRIO_CRAWLER: i32 = 72;
/// PROVISIONAL: the AI stops paying the cumulative upkeep after this many age counters (as Mystic Remora)
pub const STAIR_AGE_CAP: i64 = 3;
/// PROVISIONAL: the AI pays when a round of the engine is worth this many times the mana of the payment, 2 per age counter
pub const STAIR_PAY_RATIO: f64 = 1.5;
/// PROVISIONAL: a doomed Tombspawn is worth this fraction of its normal value to its controller's sacrifices and edicts
pub const STAIR_DOOMED: f64 = 0.1;
/// PROVISIONAL: threat value of the Stairwell for opposing removal (Grave Pact is 6.0)
pub const STAIR_PVAL: f64 = 4.5;
/// PROVISIONAL: with Eldrazi Monument out and the AI's Tombspawn made, it pays the cumulative upkeep only while the age
/// counter is at most this (0: it lets the Stairwell go after one round)
pub const STAIR_MON_PAY_AGES: i64 = 0;
/// PROVISIONAL: what a kept Tombspawn is worth in `stair_cycle` under its controller's Eldrazi Monument (a permanent 3/3
/// indestructible flier)
pub const STAIR_MON_KEEP: f64 = 1.5;
/// PROVISIONAL: the cast priority of the Stairwell with the controller's Eldrazi Monument out
pub const STAIR_PRIO_MON: i32 = 70;

/// the Stairwell is on the battlefield and phased in: its triggers happen
fn stair_live(g: &Game, s: PermId) -> bool {
    let x = g.perm(s);
    x.on_bf && !x.phased
}

/// m is a Tombspawn whose Stairwell is on the battlefield and phased in and that the destroy can kill: it is destroyed at
/// the next end step whatever happens (a phased-out Stairwell has no end-step trigger, so its tokens stay and are not
/// doomed; neither is an indestructible one, under Eldrazi Monument)
pub fn doomed(g: &Game, m: PermId) -> bool {
    match g.perm(m).data.get(DataKey::Tombspawn) {
        Some(&Val::Perm(s)) => g.perm(m).token && stair_live(g, s) && !indestructible(g, m),
        _ => false,
    }
}

/// the phased-in tokens Stairwell `s` made that are on the battlefield now
fn tombspawn_of(g: &Game, s: PermId) -> Vec<PermId> {
    g.players
        .iter()
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && x.token && x.data.get(DataKey::Tombspawn) == Some(&Val::Perm(s))
        })
        .collect()
}

/// creature cards in q's graveyard (a Stairwell counts these as its trigger resolves)
fn gy_creatures(g: &Game, q: PlayerId) -> usize {
    g.player(q).gy.iter().filter(|&&c| g.db.get(c).creature).count()
}

/// p controls a phased-in permanent card of this name
fn controls_named(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).perms.iter().any(|&m| {
        let x = g.perm(m);
        x.cd.is_some() && !x.phased && x.ability_name(&g.db) == name
    })
}

/// at the beginning of each upkeep: the token trigger (every player, their own graveyard), then, at the controller's own
/// upkeep, the cumulative upkeep. Two stack items, tokens first (limit L3: a person cannot reorder them): a Stairwell
/// that is not paid for has made this upkeep's tokens, and its leaving destroys them at once.
fn stairwell_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let ctl = g.perm(src).owner;
    // a copy of the token trigger (`stack::run_copy` runs the hook with trigger id 0) is only the token trigger: the
    // cumulative upkeep is a separate ability and is not copied
    let is_copy = g.trig_current == Some(0);
    if stair_live(g, src)
        && trigger_window(g, ctl, Some(src), "each player creates Tombspawn tokens", None)?
        && stair_live(g, src)
    {
        tombspawn_wave(g, src, p)?;
    }
    if p == ctl
        && !is_copy
        && stair_live(g, src)
        && trigger_window(g, ctl, Some(src), "cumulative upkeep {1}{B}", None)?
        && stair_live(g, src)
    {
        cumulative_upkeep(g, src, ctl)?;
    }
    Ok(())
}

/// each player, in turn order from the player whose upkeep it is, creates a 2/2 black Zombie with haste named Tombspawn
/// for each creature card in their graveyard. One effect: every count is fixed first and the triggers the tokens queue
/// wait until all of the tokens exist (the token-entering hooks, Terror of the Peaks' damage and Mirkwood Bats' drain,
/// run as each player's tokens enter, but what they kill no longer changes a later player's count).
fn tombspawn_wave(g: &mut Game, src: PermId, p: PlayerId) -> Res {
    let n_seats = g.players.len();
    let mut plan: Vec<(PlayerId, usize)> = vec![];
    for k in 0..n_seats {
        let q = PlayerId(((p.index() + k) % n_seats) as u8);
        let n = if g.player(q).alive { gy_creatures(g, q) } else { 0 };
        if n > 0 {
            plan.push((q, n));
        }
    }
    g.resolving += 1;
    let mut r = Ok(());
    for (q, n) in plan {
        if g.over || !g.player(q).alive {
            continue;
        }
        let mut spec = Tokens {
            color: Some(Colors::from_letters("B")),
            types: vec!["zombie"],
            sick: false, // haste: it can attack the turn it is made (its Kws carries haste for {T} abilities and equipment)
            ..Tokens::new(n as u32, 2)
        };
        spec.data.set(DataKey::Kws, Val::List(vec![Val::Str("haste")]));
        spec.data.set(DataKey::Tombspawn, Val::Perm(src));
        match make_tokens(g, q, spec) {
            Ok(made) => {
                // make_tokens names every token "Token" (limit L9: log lines written while they are created say so)
                for &t in &made {
                    g.perm_mut(t).name = intern("Tombspawn");
                }
                crate::glog!(g, "    Tombstone Stairwell: {} creates {} Tombspawn", g.player(q).name, made.len());
            }
            Err(e) => {
                r = Err(e);
                break;
            }
        }
    }
    g.resolving -= 1;
    r?;
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

/// the cumulative upkeep resolves: an age counter, then pay {1}{B} for each counter or sacrifice the Stairwell
fn cumulative_upkeep(g: &mut Game, src: PermId, ctl: PlayerId) -> Res {
    let age = g.perm(src).data.int(DataKey::Age) + 1;
    g.perm_mut(src).data.set(DataKey::Age, Val::Int(age));
    let pips = "B".repeat(age as usize);
    let paid = if human_of(g, ctl).is_some() {
        // practice mode: pay the cost (coloured pips included), or sacrifice it
        let what = format!("Tombstone Stairwell (cumulative upkeep, {age} age counters)");
        let cost: String = format!("{{{age}}}{}", pips.chars().map(|c| format!("{{{c}}}")).collect::<String>());
        crate::human::mana::pay_cost_ask(g, ctl, age as u32, &pips, &what, Some(format!("{what}: pay {cost}?")))?
    } else {
        stairwell_ai_pays(g, src, ctl, age)?
    };
    if !paid {
        crate::glog!(g, "    {} sacrifices Tombstone Stairwell (cumulative upkeep {})", g.player(ctl).name, age);
        die(g, src, "sac")?;
    }
    Ok(())
}

/// the AI's payment: `cycle` says whether another round is worth the mana (an upkeep is a whole turn's mana), and
/// Tombspawn sacrificed to Phyrexian Altar or Ashnod's Altar make the mana the lands lack
fn stairwell_ai_pays(g: &mut Game, src: PermId, p: PlayerId, age: i64) -> Res<bool> {
    // with Eldrazi Monument out and its own Tombspawn made, it is let go after one round (limit M9)
    if monument_live(g, p) && age > STAIR_MON_PAY_AGES && tombspawn_of(g, src).iter().any(|&m| g.perm(m).owner == p) {
        return Ok(false);
    }
    if age > STAIR_AGE_CAP || stair_cycle(g, p) < STAIR_PAY_RATIO * 2.0 * age as f64 {
        return Ok(false);
    }
    let n = age as u32;
    let pips = "B".repeat(age as usize);
    if !can_pay(g, p, n, &pips, false) {
        // altar mana from p's fresh Tombspawn (they die at this end step anyway)
        let toks: Vec<PermId> = tombspawn_of(g, src).into_iter().filter(|&m| g.perm(m).owner == p).collect();
        let altar = |name: &str| common::outlets(g, p).into_iter().find(|&o| g.perm(o).ability_name(&g.db) == name);
        let (phyrexian, ashnod) = (altar("Phyrexian Altar"), altar("Ashnod's Altar"));
        let Some((a, b)) = altar_plan(g, p, age, toks.len(), phyrexian.is_some(), ashnod.is_some()) else {
            return Ok(false);
        };
        for (i, &t) in toks.iter().enumerate() {
            let outlet = if i < a { phyrexian } else { ashnod };
            if i >= a + b || !g.perm(t).on_bf {
                break;
            }
            if let Some(o) = outlet {
                common::sac_through(g, p, o, t)?;
            }
        }
    }
    if !stair_live(g, src) || !can_pay(g, p, n, &pips, false) {
        return Ok(false);
    }
    pay(g, p, n, &pips, false)?;
    crate::glog!(g, "    {} pays {{{}}}{} for Tombstone Stairwell", g.player(p).name, n, pips.replace('B', "{B}"));
    Ok(true)
}

/// the fewest Tombspawn p must sacrifice to make the cumulative upkeep payable: (to Phyrexian Altar, to Ashnod's Altar).
/// A Phyrexian Altar's mana is any colour (it pays a {B} first, then generic); Ashnod's Altar's {C}{C} is generic.
fn altar_plan(g: &Game, p: PlayerId, age: i64, toks: usize, phy: bool, ash: bool) -> Option<(usize, usize)> {
    let age = age as usize;
    for k in 1..=toks.min(2 * age) {
        for a in (0..=k).rev() {
            let b = k - a;
            if (a > 0 && !phy) || (b > 0 && !ash) {
                continue;
            }
            let pips = age - a.min(age);
            let generic = age.saturating_sub((a - a.min(age)) + 2 * b);
            if can_pay(g, p, generic as u32, &"B".repeat(pips), false) {
                return Some((a, b));
            }
        }
    }
    None
}

/// at the beginning of each end step (any player's): destroy all tokens this Stairwell made. Before it, the AI seats
/// that can answer "in response" sacrifice their own doomed tokens through their free outlets when that is worth more
/// than the destroy alone (limit L4: this happens as the trigger resolves, with triggers resolved in between).
fn stairwell_end(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if !stair_live(g, src) || tombspawn_of(g, src).is_empty() {
        return Ok(());
    }
    let ctl = g.perm(src).owner;
    if !trigger_window(g, ctl, Some(src), "destroy all Tombspawn", None)? {
        return Ok(());
    }
    let n_seats = g.players.len();
    for k in 0..n_seats {
        let q = PlayerId(((p.index() + k) % n_seats) as u8);
        if !g.player(q).alive || human_of(g, q).is_some() || g.over {
            continue;
        }
        let doomed = tombspawn_of(g, src);
        if doomed.iter().any(|&m| g.perm(m).owner == q) {
            common::sac_doomed(g, q, &doomed)?;
        }
    }
    crate::engine::stack::flush_triggers(g)?; // what those sacrifices triggered happens before the destroy
    destroy_tombspawn(g, src)
}

/// destroy every Tombspawn of `src` at once (a death of each at the same time, so Grave Pact's edicts find real
/// creatures); they can't be regenerated. Indestructible ones survive.
fn destroy_tombspawn(g: &mut Game, src: PermId) -> Res {
    let victims = tombspawn_of(g, src);
    if victims.is_empty() {
        return Ok(());
    }
    let n = victims.iter().filter(|&&m| !indestructible(g, m)).count();
    if n > 0 {
        crate::glog!(g, "    Tombstone Stairwell: {} Tombspawn are destroyed", n);
    }
    g.batch += 1; // creatures destroyed together die simultaneously
    let prev_batch = g.cur_batch.replace(g.batch);
    let prev_noregen = std::mem::replace(&mut g.noregen, true);
    g.resolving += 1;
    let mut r = Ok(());
    for m in victims {
        r = die(g, m, "destroy");
        if r.is_err() {
            break;
        }
    }
    g.resolving -= 1;
    g.noregen = prev_noregen;
    g.cur_batch = prev_batch;
    r?;
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

/// when it leaves the battlefield: destroy all tokens it made (bounce, destroy, the upkeep sacrifice)
fn stairwell_leaves(g: &mut Game, src: Src, m: PermId) -> Res {
    if m != src || tombspawn_of(g, src).is_empty() {
        return Ok(());
    }
    let ctl = g.perm(src).owner;
    if trigger_window(g, ctl, Some(src), "destroy all Tombspawn", None)? {
        destroy_tombspawn(g, src)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ the AI's rules (all numbers PROVISIONAL)
/// what one creature of p's dying is worth to p: the shared estimate (drains, cards, edicts, with copies) plus Marionette
/// Apprentice, which the shared table leaves out (limit L11: the table is shared with every deck, so it stays as it is)
fn stair_death_value(g: &Game, p: PlayerId) -> f64 {
    let mut v = common::death_value(g, p, None);
    if controls_named(g, p, "Marionette Apprentice") {
        v += 0.8 * g.opps(p).count() as f64;
    }
    v
}

/// what one round of the Stairwell is worth to p (an upkeep of each alive player): p's own creature cards each make a
/// Tombspawn that dies (the death payoffs, the creation drain of Mirkwood Bats, fodder for an outlet), each opposing
/// creature card makes one p's Blood Artists and Syr Konrad pay for, less the damage the opposing Zombies do to p
fn stair_cycle(g: &Game, p: PlayerId) -> f64 {
    let alive = g.players.iter().filter(|q| q.alive).count() as f64;
    let opps = (alive - 1.0).max(1.0);
    let mine = gy_creatures(g, p) as f64;
    let bats = if controls_named(g, p, "Mirkwood Bats") { opps } else { 0.0 };
    // under Eldrazi Monument your tokens do not die: one is worth a kept 3/3 indestructible flier, not its death
    let per_mine =
        if monument_live(g, p) { bats + STAIR_MON_KEEP } else { stair_death_value(g, p) + bats + STAIR_FODDER };
    // the value of an opponent's Tombspawn dying to p: each Blood Artist (and the like) 1, Syr Konrad one for each opponent
    let artists = g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| {
            let x = g.perm(m);
            !x.phased && x.ability_cd().is_some_and(|c| g.db.get(c).tag(Tag::Bartist))
        })
        .count() as f64;
    let konrad = if controls_named(g, p, "Syr Konrad, the Grim") { opps } else { 0.0 };
    let any = artists + konrad;
    let mut theirs = 0.0;
    let mut threat = 0.0;
    for q in g.opps(p) {
        let n = gy_creatures(g, q) as f64;
        theirs += n * any;
        threat += n * 2.0 / opps * STAIR_LIFE_WEIGHT;
    }
    if controls_named(g, p, "Propaganda") {
        threat *= STAIR_PROPAGANDA;
    }
    alive * (mine * per_mine + theirs) - threat
}

/// the cast rule: not into a graveyard that is too thin, one the table fills faster than ours, one under Rest in Peace,
/// or with no way to use the Zombies; 72 with Gravecrawler, Phyrexian Altar and a payoff and no other Zombie (no
/// Gravecrawler in the current list: it does nothing there), else 60
fn stairwell_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if gy_creatures(g, p) < STAIR_MIN_GY || repl::no_graveyard(g, p) {
        return 0;
    }
    // a Liliana the Repentant out with no free outlet to sacrifice her through: the Stairwell's round of creature cards
    // would mill the library out under her (the AI sacrifices her first, and only an outlet can)
    if g.player(p).perms.iter().any(|&m| {
        let x = g.perm(m);
        x.on_bf && !x.phased && x.ability_name(&g.db) == "Liliana the Repentant"
    }) && common::outlets(g, p).is_empty()
    {
        return 0;
    }
    let opps = (g.players.iter().filter(|q| q.alive).count() as f64 - 1.0).max(1.0);
    let bats = if controls_named(g, p, "Mirkwood Bats") { opps } else { 0.0 };
    let dv = stair_death_value(g, p);
    let mon = monument_live(g, p);
    if !mon && dv + bats < 1.0 && common::outlets(g, p).is_empty() {
        return 0;
    }
    if stair_cycle(g, p) < STAIR_CAST_MIN {
        return 0;
    }
    // (the Crawler is sacrificed and cast again: the card, whatever abilities the permanent has now)
    let crawler = g.player(p).perms.iter().any(|&m| {
        let x = g.perm(m);
        x.on_bf && !x.phased && x.copy_name(&g.db) == "Gravecrawler"
    }) || g.player(p).gy.iter().any(|&c| &*g.db.get(c).name == "Gravecrawler");
    let other_zombie = g.creature_field(p).any(|&m| {
        g.is_creature(m)
            && !g.perm(m).phased
            && g.perm(m).ability_name(&g.db) != "Gravecrawler"
            && crate::engine::values::has_type(g, m, "zombie")
    });
    if crawler && controls_named(g, p, "Phyrexian Altar") && dv >= 1.0 && !other_zombie {
        return STAIR_PRIO_CRAWLER;
    }
    if mon { STAIR_PRIO_MON } else { STAIR_PRIO }
}

pub fn register_stairwell(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, STAIRWELL)?;
    c.upkeep = Some(stairwell_upkeep);
    c.end_step = Some(stairwell_end);
    c.leaves = Some(stairwell_leaves);
    c.prio = Some(stairwell_prio);
    c.pval = Some(STAIR_PVAL);
    Ok(())
}

// ================================================================== Eldrazi Monument
// {5} Artifact. Creatures you control get +1/+1 and have flying and indestructible. At the beginning of your upkeep,
// sacrifice a creature. If you can't, sacrifice this artifact.
//
// The three statics are compiled (data/card_overrides.toml pins them: layers 6 and 7c, tokens and later arrivals
// included). Card code: the upkeep sacrifice (`upkeep`, marked late so it resolves after the controller's other upkeep
// triggers: the Stairwell's tokens and Ophiomancer's Snake can pay it), the cast rule (`prio`) and the removal value
// (`pval`). The AI reads that must see indestructible and flying granted by it are gated on `monument_live` (one bool,
// `g.monument_deck`, in any game where no library held a Monument). The AI numbers are PROVISIONAL: guesses nothing has
// tuned, accepted by JD as such (2026-12-01) and to be tuned from the paired run.
pub const MONUMENT: &str = "Eldrazi Monument";
/// PROVISIONAL: threat value of the Monument for opposing removal (Grave Pact is 6.0)
pub const MON_PVAL: f64 = 5.0;
/// PROVISIONAL: extra threat while its controller holds Tombspawn of a live Stairwell (removing it kills the army)
pub const MON_PVAL_STAIR: f64 = 3.0;
/// PROVISIONAL: the cast priority of the Monument (the plan's outlets and payoffs are 60)
pub const MON_PRIO: i32 = 55;
/// PROVISIONAL: the cast priority with `MON_WIDE` or more creatures
pub const MON_PRIO_WIDE: i32 = 62;
/// PROVISIONAL: a board this wide makes an anthem and wipe protection worth more
pub const MON_WIDE: usize = 4;
/// PROVISIONAL: the cast priority when its controller's Tombspawn are doomed now (the Monument saves the wave)
pub const MON_PRIO_STAIR: i32 = 80;
/// PROVISIONAL: added to the sacrifice value of a creature under its controller's Monument (it is a permanent
/// indestructible flier: kept unless one death pays about 4)
pub const MON_KEEP: f64 = 1.0;

/// p controls a phased-in Eldrazi Monument that has its abilities: the gate of every Monument-aware AI read. One bool
/// read (`g.monument_deck`) in any game where no library held a Monument.
pub fn monument_live(g: &Game, p: PlayerId) -> bool {
    g.monument_deck
        && g.player(p).perms.iter().any(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && x.ability_cd().is_some_and(|c| &*g.db.get(c).name == MONUMENT)
        })
}

/// m is a creature under its controller's live Monument that cannot be destroyed (a destroy-wipe or a lethal block
/// does nothing to it; -X/-X, exile, bounce and sacrifice still do)
pub fn monument_shields(g: &Game, m: PermId) -> bool {
    g.is_creature(m) && monument_live(g, g.perm(m).owner) && indestructible(g, m)
}

/// how much the Monument's sacrifice minds losing m: 0 a token or a creature borrowed until end of turn; 1 one that
/// comes back (Marchesa's return, Mikaeus's undying, printed undying); 3 a key piece (the commander, Mikaeus,
/// Yawgmoth); 2 the rest
fn mon_tier(g: &Game, p: PlayerId, m: PermId) -> u8 {
    let x = g.perm(m);
    if x.token || g.player(p).borrowed.contains(&m) {
        return 0;
    }
    if returns(g, m) {
        return 1;
    }
    if let Some(cd) = x.cd {
        // (Mikaeus's undying is his, so a creature without abilities of its own has it too, as `die` gives it)
        let d = g.db.get(cd);
        let back = x.plus <= 0
            && x.orig == p
            && !g.player(p).is_commander(x.real_card())
            && !repl::no_graveyard(g, p)
            && ((has(g, p, Tag::Mikaeus) && d.creature && !d.tag(Tag::Human) && !d.tag(Tag::Mikaeus) && !x.undying)
                || !x.neutered && d.has_kw("undying"));
        if back {
            return 1;
        }
        if x.is_cmd || !x.neutered && matches!(&*d.name, "Mikaeus, the Unhallowed" | "Yawgmoth, Thran Physician") {
            return 3;
        }
    }
    2
}

/// the creature the Monument eats: lowest tier, then the lowest sacrifice value (edict_nth's reading)
fn monument_fodder(g: &Game, p: PlayerId, cr: &[PermId]) -> Option<PermId> {
    crate::ai::values::read_as(g, p, || {
        min_by(cr, |m| 100.0 * mon_tier(g, p, m) as f64 + sac_worth(g, m) + crate::ai::table_fixes::steal_cost(g, p, m))
    })
}

/// at the beginning of your upkeep: sacrifice a creature; if you can't, sacrifice this artifact. Not an intervening
/// "if": it resolves even if the Monument has left (then there is no artifact to sacrifice).
fn monument_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let ctl = crate::engine::hooks::trigger_controller(g, src);
    if p != ctl {
        return Ok(()); // "your upkeep" only (no trigger at another player's upkeep)
    }
    if !trigger_window(g, ctl, Some(src), "sacrifice a creature", Some(4.0))? {
        return Ok(());
    }
    let cr: Vec<PermId> = g
        .creature_field(ctl)
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && g.is_creature(m) && !no_sac(g, m)
        })
        .collect();
    if cr.is_empty() {
        if g.perm(src).on_bf && g.perm(src).owner == ctl {
            crate::glog!(g, "    {} controls no creature: Eldrazi Monument is sacrificed", g.player(ctl).name);
            die(g, src, "sac")?;
        }
        return Ok(());
    }
    if human_of(g, ctl).is_some() {
        return choices::sacrifice_creature(g, ctl, &cr, "Eldrazi Monument: sacrifice a creature");
    }
    let m = monument_fodder(g, ctl, &cr).expect("cr is not empty");
    crate::glog!(g, "    {} sacrifices {} to Eldrazi Monument", g.player(ctl).name, g.perm(m).name);
    die(g, m, "sac")
}

/// the cast rule: not with fewer than two creatures and one expendable, unless the table makes a body before its trigger
/// resolves (Ophiomancer, or a live Stairwell with creature cards in the graveyard); 80 when its Tombspawn are doomed
/// now, 62 on a wide board, else 55
fn monument_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let cr: Vec<PermId> = g.creature_field(p).copied().filter(|&m| !g.perm(m).phased && g.is_creature(m)).collect();
    let exp = cr.iter().filter(|&&m| mon_tier(g, p, m) <= 1).count();
    let stair = g.player(p).perms.iter().any(|&m| g.perm(m).ability_name(&g.db) == STAIRWELL && stair_live(g, m))
        && gy_creatures(g, p) >= 1;
    let engine = controls_named(g, p, "Ophiomancer") || stair;
    if !(engine || (cr.len() >= 2 && exp >= 1)) {
        return 0;
    }
    if cr.iter().any(|&m| doomed(g, m) && g.perm(m).owner == p) {
        return MON_PRIO_STAIR;
    }
    if cr.len() >= MON_WIDE { MON_PRIO_WIDE } else { MON_PRIO }
}

/// opposing removal aims at a Monument whose controller holds Tombspawn of a live Stairwell (removing it kills the army)
pub fn monument_threat(g: &Game, m: PermId, c: CardId) -> f64 {
    let x = g.perm(m);
    if &*g.db.get(c).name != MONUMENT || !x.on_bf {
        return 0.0; // every other permanent: one name compare, no change
    }
    let p = x.owner;
    let army = g.player(p).perms.iter().any(|&t| {
        let y = g.perm(t);
        y.token && !y.phased && matches!(y.data.get(DataKey::Tombspawn), Some(&Val::Perm(s)) if stair_live(g, s))
    });
    if army { MON_PVAL_STAIR } else { 0.0 }
}

pub fn register_monument(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, MONUMENT)?;
    c.upkeep = Some(monument_upkeep);
    c.prio = Some(monument_prio);
    c.pval = Some(MON_PVAL);
    *c = c.late(Event::Upkeep); // after the controller's other upkeep triggers: the Stairwell's tokens can pay it
    Ok(())
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, MARCHESA)?;
    c.etb = Some(marchesa_etb);
    at_once(c, Event::Etb, true);
    let c = r.card(db, "Coalition Relic")?;
    c.end_step = Some(relic_charge);
    at_once(c, Event::EndStep, true);
    c.upkeep = Some(relic_release);
    r.card(db, "Notion Thief")?.hand_options = Some(thief_flash);
    r.card(db, "Hellkite Tyrant")?.upkeep = Some(tyrant);
    r.card(db, "Accursed Marauder")?.etb = Some(marauder);
    register_stairwell(r, db)?;
    register_monument(r, db)?;
    Ok(())
}
