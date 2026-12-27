//! What a damage event does, in one place.
//!
//! - The amount: `amount`, after independently ordered replacement and prevention effects (CR 616.1).
//!   Prevention is asked after it (`life::damage_is_prevented`, `life::prevents_damage`). 0 damage does nothing.
//! - One event: everything dealt at once has its amounts worked out on the board as it was before the event, is dealt,
//!   and only then do the deaths happen (`removal::at_once`, the `Event` a damage event carries in `Game::dmg_event`).
//! - Ward is asked once of each spell or ability that targets, whatever becomes of the damage (`ward`).
//! - A planeswalker loses that much loyalty (`planeswalker`).

use crate::engine::zones::Zone;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;
use crate::sym::Sym;
use crate::tag::Tag;

/// the multiplier for damage from a source of `by`'s (the permanent `from`, if it is one) to a permanent or player of
/// `to`'s: Fiery Emancipation and Angrath's Marauders on anything, its controller's own included; Twinflame Tyrant on
/// opponents only; Trance Kuja's Flare Star for a Wizard's damage
pub fn times(g: &Game, by: PlayerId, from: Option<PermId>, to: PlayerId) -> i32 {
    let k = if by == to { crate::engine::combat::fiery_any(g, by) } else { crate::engine::combat::fiery(g, by) };
    let from = from.filter(|&m| g.perm(m).owner == by);
    k.saturating_mul(crate::impls::kuja::flare_star(g, from))
}

/// what is added to damage from a source of `by`'s to an opponent or an opponent's permanent: Thor, Asgard's Avenger
/// ("another source you control")
pub fn plus(g: &Game, by: PlayerId, from: Option<PermId>, to: PlayerId) -> i32 {
    if by == to {
        return 0;
    }
    let thor = |&m: &PermId| {
        let x = g.perm(m);
        Some(m) != from
            && !x.phased
            && crate::engine::chars::abilities_on(g, m)
            && x.cd.is_some_and(|c| g.db.get(c).tags.has(Tag::Thor))
    };
    g.player(by).perms.iter().filter(|&m| thor(m)).count() as i32
}

/// A replacement/prevention step. Keep each effect separate so its affected player may order it (CR 616.1).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Half,
    Multiply(i32),
    Add,
}
impl Change {
    fn apply(self, n: i32) -> i32 {
        if n <= 0 {
            return 0;
        } // CR 120.8: no damage event remains
        match self {
            Self::Half => n / 2,
            Self::Multiply(k) => n.saturating_mul(k),
            Self::Add => n.saturating_add(1),
        }
    }
    fn rank(self) -> u8 {
        match self {
            Self::Half => 0,
            Self::Multiply(_) => 1,
            Self::Add => 2,
        }
    }
    fn label(self) -> String {
        match self {
            Self::Half => "prevent half, rounded up (Gisela)".into(),
            Self::Multiply(k) => format!("multiply damage by {k}"),
            Self::Add => "add 1 damage (Thor)".into(),
        }
    }
}
fn changes(g: &Game, by: Option<PlayerId>, from: Option<PermId>, to: PlayerId) -> Vec<Change> {
    let mut out = vec![];
    let (half, double) = crate::impls::t3_aurelia::gisela_effects(g, to);
    if !g.unpreventable() {
        out.extend((0..half).map(|_| Change::Half));
    }
    out.extend((0..double).map(|_| Change::Multiply(2)));
    if let Some(by) = by {
        for &m in &g.player(by).perms {
            let x = g.perm(m);
            if x.phased || !crate::engine::chars::abilities_on(g, m) {
                continue;
            }
            let k = match crate::engine::values::card_name(g, m) {
                Some("Fiery Emancipation") => 3,
                Some("Angrath's Marauders") => 2,
                Some("Twinflame Tyrant") if by != to => 2,
                _ => 1,
            };
            if k != 1 {
                out.push(Change::Multiply(k));
            }
        }
        let k = crate::impls::kuja::flare_star(g, from.filter(|&m| g.perm(m).owner == by));
        if k != 1 {
            out.push(Change::Multiply(k));
        }
        out.extend((0..plus(g, by, from, to)).map(|_| Change::Add));
    }
    let k = crate::engine::life::stagger_mult(g, to);
    if k != 1 {
        out.push(Change::Multiply(k));
    }
    out.sort_by_key(|c| c.rank());
    out
}
fn ordered(n: i32, cs: &[Change]) -> i32 {
    cs.iter().fold(n.max(0), |n, c| c.apply(n))
}
/// The damage after replacements, in the order minimizing damage for the affected player. Estimates use this same
/// calculation; actual events use `chosen_amount` so a person can choose another legal order.
pub fn amount(g: &Game, by: Option<PlayerId>, from: Option<PermId>, to: PlayerId, n: i32) -> i32 {
    ordered(n, &changes(g, by, from, to))
}
pub fn chosen_amount(g: &Game, by: Option<PlayerId>, from: Option<PermId>, to: PlayerId, n: i32) -> Res<i32> {
    let mut cs = changes(g, by, from, to);
    let mut n = n.max(0);
    while !cs.is_empty() && n > 0 {
        let mut high = cs.clone();
        high.sort_by_key(|c| match c {
            Change::Add => 0,
            Change::Multiply(_) => 1,
            Change::Half => 2,
        });
        if !crate::human::is_human(g, to) || ordered(n, &cs) == ordered(n, &high) {
            return Ok(ordered(n, &cs));
        }
        let labels = cs.iter().map(|c| c.label()).collect::<Vec<_>>();
        let i = crate::human::choices::choose_one(g, to, "replacement", "Damage: apply which effect next?", &labels)?;
        n = cs.remove(i).apply(n);
    }
    Ok(n)
}

/// Source prevention common to player and permanent damage; combat-only fogs never stop noncombat damage.
pub fn source_prevented(g: &Game, from: Option<PermId>, combat: bool) -> bool {
    from.is_some_and(|m| {
        if combat {
            crate::engine::repl::source_prevented(g, m) || crate::engine::repl::dovin(g, m)
        } else {
            !g.unpreventable()
                && (crate::impls::mine::damage_prevented(g, m) || crate::impls::rules::dovin_blocked(g, m))
        }
    })
}

// ------------------------------------------------------------------ one event
/// a death the event's damage brought, held until all of it has been dealt
#[derive(Debug, Clone)]
struct Death {
    m: PermId,
    cause: Sym,
    by: Option<PlayerId>,
    noregen: bool,
    exile: bool,
    /// logged if it does leave the battlefield
    note: Option<String>,
}

/// the damage event under way (`Game::dmg_event`)
#[derive(Debug, Clone, Default)]
pub struct Event {
    deaths: Vec<Death>,
    /// creatures to look at for a toughness of 0 once all is dealt
    shrunk: Vec<PermId>,
    /// (target, was the ward paid): asked once for the spell or ability
    warded: Vec<(PermId, bool)>,
    /// a state-based check was put off
    pub skipped: bool,
}

impl Event {
    /// all the damage has been dealt: what it killed dies together
    pub(crate) fn finish(&self, g: &mut Game) -> Res {
        for d in &self.deaths {
            if !g.perm(d.m).on_bf {
                continue;
            }
            perform(g, d)?;
        }
        if !self.shrunk.is_empty() {
            crate::engine::life::die_without_toughness(g, &self.shrunk)?;
        }
        Ok(())
    }
}

fn perform(g: &mut Game, d: &Death) -> Res {
    let r = if d.exile {
        crate::engine::zones::exile_perm(g, d.m)
    } else {
        g.noregen = d.noregen;
        let prev = std::mem::replace(&mut g.destroyer, d.by); // Karmic Justice: who destroyed it
        let r = crate::engine::zones::die(g, d.m, d.cause);
        g.noregen = false;
        g.destroyer = prev;
        r
    };
    if let Some(line) = d.note.as_ref().filter(|_| !g.perm(d.m).on_bf) {
        crate::glog!(g, "{line}");
    }
    r
}

/// log `line` when m, which is to die as the event under way ends, has left the battlefield
pub(crate) fn note_death(g: &mut Game, m: PermId, line: impl FnOnce() -> String) {
    if let Some(d) = g.dmg_event.as_mut().and_then(|e| e.deaths.iter_mut().find(|d| d.m == m)) {
        d.note = Some(line());
    }
}

/// A copy of a game taken inside a damage event plays on without the call that was dealing it: what has been dealt
/// takes effect at once (a copy with the event left open would never see those deaths, or look at any state again).
pub(crate) fn settle(g: &mut Game) -> Res {
    let Some(e) = g.dmg_event.take() else { return Ok(()) };
    e.finish(g)?;
    crate::engine::life::check_state(g)
}

/// is m already to die when the event under way ends?
pub(crate) fn dying(g: &Game, m: PermId) -> bool {
    g.dmg_event.as_ref().is_some_and(|e| e.deaths.iter().any(|d| d.m == m))
}

/// m dies (or is exiled instead) of damage: at once, or with the rest of the event's deaths
pub(crate) fn kill(g: &mut Game, m: PermId, cause: Sym, by: Option<PlayerId>, noregen: bool, exile: bool) -> Res {
    let d = Death { m, cause, by, noregen, exile, note: None };
    match g.dmg_event.as_mut() {
        Some(e) => {
            if !e.deaths.iter().any(|x| x.m == m) {
                e.deaths.push(d);
            }
            Ok(())
        }
        None => perform(g, &d),
    }
}

/// within an event, the look for creatures left with no toughness waits for its end: true if it was put off
pub(crate) fn look_later(g: &mut Game, ms: &[PermId]) -> bool {
    let Some(e) = g.dmg_event.as_mut() else { return false };
    for &m in ms {
        if !e.shrunk.contains(&m) {
            e.shrunk.push(m);
        }
    }
    true
}

/// `ward::pay_ward`, once for each spell or ability: the same event asks the same target once
pub fn ward(g: &mut Game, actor: PlayerId, m: PermId) -> Res<bool> {
    if actor == g.perm(m).owner || !g.perm(m).on_bf || g.perm(m).phased {
        return Ok(true);
    }
    if let Some(&(_, paid)) = g.dmg_event.as_ref().and_then(|e| e.warded.iter().find(|x| x.0 == m)) {
        return Ok(paid);
    }
    let paid = crate::engine::ward::pay_ward_once(g, actor, m)?;
    if let Some(e) = g.dmg_event.as_mut() {
        e.warded.push((m, paid));
    }
    Ok(paid)
}

/// Complete a resolver's target list before any effect, reusing payments made by the enclosing spell scope.
pub fn with_targets(g: &mut Game, actor: PlayerId, targets: &[PermId], effect: impl FnOnce(&mut Game) -> Res) -> Res {
    crate::engine::removal::at_once(g, |g| {
        for &m in targets {
            if g.perm(m).on_bf && !g.perm(m).phased && !ward(g, actor, m)? {
                return Ok(());
            }
        }
        effect(g)
    })
}

/// Settle every ward before the first effect. A spell, ability or copy has its own payment scope even inside another
/// resolving event. Damage helpers within it reuse these results instead of charging again.
pub fn targeted(g: &mut Game, actor: PlayerId, targets: &[PermId], effect: impl FnOnce(&mut Game) -> Res) -> Res {
    if targets.is_empty() {
        return effect(g);
    }
    crate::engine::removal::at_once(g, |g| {
        let outer = std::mem::take(&mut g.dmg_event.as_mut().unwrap().warded);
        let result = (|| {
            for &m in targets {
                if g.perm(m).on_bf && !ward(g, actor, m)? {
                    return Ok(());
                }
            }
            effect(g)
        })();
        g.dmg_event.as_mut().unwrap().warded = outer;
        result
    })
}

// ------------------------------------------------------------------ planeswalkers
/// is w a planeswalker that is not a creature now?
pub fn is_walker(g: &Game, w: PermId) -> bool {
    g.perm(w).loyalty.is_some() && !g.is_creature(w)
}

/// `n` damage from a source of `by`'s (the permanent `from`, if it is one) to planeswalker w, a target of `spell` or
/// of an ability: ward, the amount, prevention, then that much loyalty. Returns the damage dealt, what lifelink reads.
/// At no loyalty it goes to its owner's graveyard (with the event's other deaths)
pub fn planeswalker(
    g: &mut Game,
    by: PlayerId,
    from: Option<PermId>,
    w: PermId,
    n: i32,
    spell: Option<CardId>,
) -> Res<i32> {
    let x = g.perm(w);
    if !x.on_bf || x.phased || x.loyalty.is_none() {
        return Ok(0);
    }
    if !ward(g, by, w)? {
        return Ok(0);
    }
    walker_hit(g, by, from, w, n, spell)
}

/// `planeswalker` for damage that targets nothing (an "each" effect): no ward
pub fn walker_hit(
    g: &mut Game,
    by: PlayerId,
    from: Option<PermId>,
    w: PermId,
    n: i32,
    spell: Option<CardId>,
) -> Res<i32> {
    let x = g.perm(w);
    if !x.on_bf || x.phased || x.loyalty.is_none() {
        return Ok(0);
    }
    let owner = x.owner;
    let d = chosen_amount(g, Some(by), from, owner, n)?;
    if d <= 0 {
        return Ok(0);
    }
    if crate::engine::life::damage_is_prevented(g, from, w) {
        crate::glog!(g, "    the damage to {} is prevented", g.perm(w).name);
        return Ok(0);
    }
    lose_loyalty(g, w, d);
    if g.perm(w).loyalty.is_some_and(|l| l <= 0) {
        let exile = spell.is_some_and(|s| g.db.get(s).tags.has(Tag::Exiledie));
        walker_dies(g, w, exile)?;
    }
    Ok(d)
}

/// damage takes d loyalty from planeswalker w
pub(crate) fn lose_loyalty(g: &mut Game, w: PermId, d: i32) {
    let l = g.perm(w).loyalty.unwrap_or(0).saturating_sub(d);
    g.perm_mut(w).loyalty = Some(l);
}

/// a planeswalker with no loyalty is put into its owner's graveyard
fn walker_dies(g: &mut Game, w: PermId, exile: bool) -> Res {
    if let Some(e) = g.dmg_event.as_mut() {
        if !e.deaths.iter().any(|x| x.m == w) {
            e.deaths.push(Death {
                m: w,
                cause: crate::sym::intern("sba"),
                by: None,
                noregen: false,
                exile,
                note: None,
            });
        }
        return Ok(());
    }
    if exile {
        return crate::engine::zones::exile_perm(g, w);
    }
    let (name, owner) = (g.perm(w).name, g.perm(w).owner);
    crate::engine::zones::leave(g, w)?;
    crate::engine::zones::to_zone_card(g, w, Zone::Gy);
    *g.player_mut(owner).lost_names.entry(name).or_insert(0) += 1;
    Ok(())
}

/// Targeted noncombat damage to a battle: the same source, ward, replacement and prevention checks as a walker.
pub fn battle(g: &mut Game, by: PlayerId, from: Option<PermId>, w: PermId, n: i32) -> Res<i32> {
    if !g.perm(w).on_bf || g.perm(w).phased || !ward(g, by, w)? {
        return Ok(0);
    }
    if crate::engine::life::damage_is_prevented(g, from, w) {
        return Ok(0);
    }
    let d = chosen_amount(g, Some(by), from, g.perm(w).owner, n)?;
    if d > 0 {
        let owner = g.perm(w).owner;
        if let Some(src) = from {
            crate::impls::card_models3::battle_mark(g, src, w, d);
        } else {
            let left = crate::impls::card_models3::defense(g, w).saturating_sub(d).max(0);
            g.perm_mut(w).data.set(crate::state::DataKey::Defense, crate::state::Val::Int(left as i64));
        }
        if crate::impls::card_models3::defense(g, w) <= 0 {
            crate::impls::card_models3::battle_defeated(g, owner, w)?;
        }
    }
    Ok(d)
}
