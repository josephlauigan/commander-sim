//! Life, damage to players, state-based checks and elimination (engine.py: lose_life ... eliminate).

use crate::engine::hooks;
use crate::engine::repl;
use crate::engine::values::chasm;
use crate::flow::Res;
use crate::hooks::{Call, Event};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::noncombat_damage;
use crate::state::{DataKey, Game, Val};
use crate::sym::{Sym, intern};

/// lose_life kinds that are damage (prevented by protection); 'drain' and 'other' are life loss. 'triggers' is mostly
/// damage (Orcish Bowmasters, Kaervek, the ability language's damage); Undermine passes damage = Some(false).
pub const DAMAGE_KINDS: [&str; 4] = ["combat", "burn", "aether", "triggers"];

/// Life totals stay within +-LIFE_CAP (2^30). A Thrakkus-style doubling or a Fiery Emancipation stack can push a total
/// toward `i32::MIN` / `MAX`, and the many `life - cost` and `life + power` checks around the AI would then overflow
/// (release builds check). A total past a billion is lethal or untouchable already, so the clamp changes no game that
/// stayed in range.
pub const LIFE_CAP: i32 = 1 << 30;

/// The key of the life-loss event now under way: (game work, stack pushes). Losses with the same key are one event, so a
/// trigger for "one or more opponents lose life" (Ob Nixilis, Captive Kingpin; Emet-Selch of the Third Seat) queues once
/// for the opponents who lose life together
pub fn loss_event_key(g: &Game) -> (i64, i64) {
    (g.work as i64, g.stack_pushes as i64)
}

/// Would losing n life put q out of the game? The question behind every drain chosen to kill (for damage ask
/// `damage_kills`): a life total that can't change loses nothing, and a player who can't lose stays in, Phyrexian
/// Unlife's controller at 0 or less life included. Bloodletter of Aclazotz doubles the loss.
pub fn would_die(g: &Game, q: PlayerId, n: i32) -> bool {
    let x = g.player(q);
    !x.life_locked
        && x.life <= crate::impls::t45_edgar::bloodletter(g, q, n)
        && !crate::impls::t0_giada::cant_lose(g, q)
        && !crate::impls::tymna_cards::unlife(g, q)
}

/// Would n damage from `actor`'s permanent `from` (None: a spell or ability with no permanent) put q out of the game?
/// The question behind every burn and ping chosen to kill: what is really dealt, and where it goes.
pub fn damage_kills(g: &Game, actor: Option<PlayerId>, from: Option<PermId>, q: PlayerId, n: i32) -> bool {
    if crate::engine::damage::source_prevented(g, from, false) || crate::impls::t12_lightpaws::pariah_of(g, q).is_some()
    {
        return false;
    }
    let n = crate::engine::damage::amount(g, actor, from, q, n);
    if from.is_some_and(|s| crate::engine::combat::kw(g, s, "infect")) {
        return poison_kills(g, actor.unwrap_or(q), q, n);
    }
    amount_kills(g, actor, q, n)
}

/// `damage_kills` for an amount the multipliers have already been applied to (attackers' damage, added up)
pub fn amount_kills(g: &Game, actor: Option<PlayerId>, q: PlayerId, n: i32) -> bool {
    if n <= 0 || prevents_damage(g, q, actor) || crate::impls::t12_lightpaws::pariah_of(g, q).is_some() {
        return false;
    }
    let x = g.player(q);
    if x.life <= 0 && crate::impls::tymna_cards::unlife(g, q) {
        // Phyrexian Unlife: the damage is dealt as poison counters
        let k = repl::counters(g, actor.unwrap_or(q), repl::On::Player(q), repl::Ctr::Poison, n, repl::Path::POISON);
        return repl::poison_ok(g, q)
            && (x.poison as i32).saturating_add(k) >= 10
            && !crate::impls::t0_giada::cant_lose(g, q);
    }
    let mut left = n;
    if x.life >= 1 && crate::impls::alela::serra_floor(g, q, &mut left) {
        return false;
    }
    if crate::impls::t6_stax::grace_active(g, q) {
        return false; // Angel's Grace: damage leaves 1 life
    }
    would_die(g, q, left)
}

/// The face a burn or drain takes when it kills nobody: the lowest life among those it can still take from, else the
/// lowest (it has to aim somewhere)
pub fn lowest_face(g: &Game, faces: &[PlayerId]) -> Option<PlayerId> {
    let spared = |q: PlayerId| g.player(q).life_locked || crate::impls::t0_giada::cant_lose(g, q);
    faces.iter().copied().min_by_key(|&q| (spared(q), g.player(q).life))
}

fn poison_kills(g: &Game, by: PlayerId, q: PlayerId, n: i32) -> bool {
    n > 0
        && !prevents_damage(g, q, Some(by))
        && repl::poison_ok(g, q)
        && (g.player(q).poison as i32).saturating_add(repl::counters(
            g,
            by,
            repl::On::Player(q),
            repl::Ctr::Poison,
            n,
            repl::Path::POISON,
        )) >= 10
        && !crate::impls::t0_giada::cant_lose(g, q)
}

/// p loses n life (or is dealt n damage) from src. Python's `lose_life`.
pub fn lose_life(g: &mut Game, p: PlayerId, n: i32, src: Option<PlayerId>, kind: Sym, damage: Option<bool>) -> Res {
    lose_life_dealt(g, p, n, src, kind, damage).map(|_| ())
}

/// noncombat damage was dealt to p where no life is lost (poison, a floor, a locked total): it is remembered as damage
/// all the same
fn noncombat_marks(g: &mut Game, p: PlayerId, src: Option<PlayerId>, dealt: i32) -> Res {
    g.player_mut(p).nc_dmg_this = true;
    match src.filter(|&s| s != p) {
        Some(s) if dealt >= 5 => crate::impls::t45_miirym::champion_hit(g, s, dealt),
        _ => Ok(()),
    }
}

/// `lose_life`, returning the damage that was dealt to p (what a source with lifelink gains, CR 702.15b): the amount
/// after Fiery Emancipation, Stagger and Gisela changed it, and after prevention (0 when it was prevented, when p is
/// dead, or when the loss was not damage). A locked life total (Flare of Fortitude) does not stop damage, only the loss of
/// life, so it counts; Teferi's Protection also gives protection, which is prevention. Bloodletter of Aclazotz replaces the
/// life loss, not the damage (CR 120.4c). A floor on life (Angel's Grace, Serra's emblem), Pariah and Phyrexian Unlife
/// change where the damage goes, not how much was dealt, so the full amount counts.
pub fn lose_life_dealt(
    g: &mut Game,
    p: PlayerId,
    n: i32,
    src: Option<PlayerId>,
    kind: Sym,
    damage: Option<bool>,
) -> Res<i32> {
    let pl = g.player(p);
    let locked = pl.life_locked;
    if n <= 0 || !pl.alive {
        return Ok(0);
    }
    let damage = damage.unwrap_or(DAMAGE_KINDS.contains(&kind));
    let mut n = n;
    if damage {
        // (the permanent dealing it, where the caller says: `Game::damage_src`)
        if crate::engine::damage::source_prevented(g, g.damage_src, kind == "combat") {
            return Ok(0);
        }
        n = crate::engine::damage::chosen_amount(g, src, g.damage_src, p, n)?;
        if n <= 0 {
            return Ok(0);
        }
    }
    let dealt_n = n; // the damage dealt: Bloodletter's doubling below is of the life lost
    if damage && prevents_damage(g, p, src) {
        g.player_mut(p).stat("dmg_prevented", n as i64);
        crate::glog!(g, "    {} damage to {} is prevented", n, g.player(p).name);
        return Ok(0);
    }
    let noncombat = damage && kind != "combat"; // raises `Event::DamageOpp` when it reaches p
    if damage && noncombat_damage::infects(g) {
        // poison counters instead of life loss (CR 120.3b), a locked life total or not
        if noncombat && crate::impls::t12_lightpaws::pariah_take(g, p, dealt_n) {
            crate::impls::t12_lightpaws::pariah_finish(g)?;
            return Ok(dealt_n);
        }
        noncombat_damage::infect(g, src, p, dealt_n);
        if noncombat {
            noncombat_marks(g, p, src, dealt_n)?;
            noncombat_damage::dealt(g, src, p, dealt_n)?;
            check_state(g)?;
        }
        return Ok(dealt_n);
    }
    if locked {
        // the life total can't change: nothing is lost, but damage that is not prevented was dealt
        if !damage {
            return Ok(0);
        }
        crate::impls::tymna_cards::unlife_infect(g, src.unwrap_or(p), p, dealt_n);
        if noncombat {
            noncombat_marks(g, p, src, dealt_n)?;
            noncombat_damage::dealt(g, src, p, dealt_n)?;
        }
        return Ok(dealt_n);
    }
    n = crate::impls::t45_edgar::bloodletter(g, p, n); // --- Tiers 4/5 (edgar): Bloodletter of Aclazotz
    if damage && prevents_damage(g, p, src) {
        g.player_mut(p).stat("dmg_prevented", n as i64);
        crate::glog!(g, "    {} damage to {} is prevented", n, g.player(p).name);
        return Ok(0);
    }
    let dealt = if damage { dealt_n } else { 0 };
    if damage && kind != "combat" && crate::impls::t12_lightpaws::pariah_take(g, p, n) {
        crate::impls::t12_lightpaws::pariah_finish(g)?; // --- Tiers 1/2 (lightpaws): Pariah
        return Ok(dealt);
    }
    if damage && crate::impls::alela::serra_floor(g, p, &mut n) {
        if noncombat {
            noncombat_marks(g, p, src, dealt_n)?;
            noncombat_damage::dealt(g, src, p, dealt_n)?;
        }
        return Ok(dealt); // Serra the Benevolent's emblem left nothing to lose
    }
    if damage && kind != "combat" {
        g.player_mut(p).nc_dmg_this = true;
    }
    // (as many counters as the damage dealt: Bloodletter doubles a life loss, and there is none)
    if damage && crate::impls::tymna_cards::unlife_infect(g, src.unwrap_or(p), p, dealt_n) {
        if noncombat {
            noncombat_marks(g, p, src, dealt_n)?;
            noncombat_damage::dealt(g, src, p, dealt_n)?;
        }
        return Ok(dealt); // Phyrexian Unlife at 0 or less life: the damage is dealt as poison counters
    }
    // Angel's Grace is cast before the loss that would kill (a Tier 6 seat holding it), so that what its cast sets off
    // happens while it is still on the stack
    if n >= g.player(p).life
        && g.humans.get(p).is_none()
        && crate::impls::t6_plans::is_t6(g, p)
        && !crate::impls::t6_stax::grace_active(g, p)
        && !crate::impls::t0_giada::cant_lose(g, p)
    {
        crate::ai::t6_table::grace_save(g, p)?;
        if !g.player(p).alive {
            return Ok(0);
        }
    }
    // --- card-models-3: Angel's Grace: damage that would reduce p's life total to less than 1 reduces it to 1
    let n = if damage && n > 0 && crate::impls::t6_stax::grace_active(g, p) {
        n.min((g.player(p).life - 1).max(0))
    } else {
        n
    };
    crate::impls::t45_krenko::speed_up(g, p); // --- Tiers 4/5 (krenko): an opponent of the active player lost life
    let st = g.turn_stamp();
    let pl = g.player_mut(p);
    pl.life = pl.life.saturating_sub(n).max(-LIFE_CAP); // --- urdragon: a huge power (Thrakkus doublings) can pass i32
    let before = pl.lost_turn.filter(|x| x.0 == st).map_or(0, |x| x.1);
    pl.lost_turn = Some((st, before.saturating_add(n))); // Bloodsoaked Insight, Archfiend, Y'shtola
    if !g.hooks.is_empty() && n > 0 {
        hooks::fire_trigger(g, Event::LoseLife, Call::Life { p, n, first: false })?;
    }
    match src {
        Some(s) if s != p => {
            let pl = g.player_mut(p);
            pl.last_src = Some(s);
            pl.last_kind = kind;
            let sp = g.player_mut(s);
            sp.stat("dmg_dealt", n as i64);
            sp.stat(intern(&format!("dmgk_{kind}")), n as i64);
            sp.hit_turn = sp.turns as i32;
        }
        None => g.player_mut(p).last_src = None,
        _ => {}
    }
    crate::ai::note_damage(g, p, src, n);
    // --- Tiers 4/5 (miirym): Dragonborn Champion: a source of s's dealt 5 or more damage to a player
    if damage
        && n >= 5
        && let Some(s) = src.filter(|&s| s != p)
    {
        crate::impls::t45_miirym::champion_hit(g, s, n)?;
    }
    if noncombat {
        noncombat_damage::dealt(g, src, p, dealt_n)?;
    }
    Ok(dealt)
}

/// What `n` damage from a source of p's own (Ancient Tomb, City of Brass, a pain land) would take from p now, as
/// `lose_life_dealt` takes it, without doing it: (the life lost, the part of it that can take p to 0). The mana planner
/// reads it. Prevented damage and a locked life total lose nothing; under Angel's Grace or Serra's emblem the damage can't
/// take the last point. Pariah is not counted (the damage is dealt to the creature: the planner treats it as p's)
pub fn self_damage(g: &Game, p: PlayerId, n: i32) -> (i32, i32) {
    let pl = g.player(p);
    if n <= 0 || pl.life_locked || prevents_damage(g, p, Some(p)) {
        return (0, 0);
    }
    let n = crate::engine::damage::amount(g, Some(p), None, p, n);
    let n = crate::impls::t45_edgar::bloodletter(g, p, n);
    let floored = crate::impls::t6_stax::grace_active(g, p)
        || (pl.emblems.contains(&"serra") && pl.perms.iter().any(|&m| !g.perm(m).phased && g.is_creature(m)));
    (n, if floored { 0 } else { n })
}

/// the damage `n` from p's permanent `src` (if any) to the creature `m` as it is dealt: `damage::amount` changes the
/// amount, and damage that is prevented (a prevention effect on `m`, protection, a source whose damage
/// is prevented) is 0. Lifelink gains this, however much toughness `m` has. Only Old Fat Spider's prevention of all of a
/// creature's damage applies (not the combat-only fogs: this is not combat damage).
pub fn creature_damage(g: &Game, actor: PlayerId, src: Option<PermId>, m: PermId, n: i32) -> i32 {
    if n <= 0 {
        return 0;
    }
    let n = crate::engine::damage::amount(g, Some(actor), src, g.perm(m).owner, n);
    if damage_is_prevented(g, src, m) {
        return 0;
    }
    n
}

fn chosen_creature_damage(g: &Game, actor: PlayerId, src: Option<PermId>, m: PermId, n: i32) -> Res<i32> {
    if damage_is_prevented(g, src, m) {
        return Ok(0);
    }
    crate::engine::damage::chosen_amount(g, Some(actor), src, g.perm(m).owner, n)
}

/// is all damage from `src` to creature m prevented: by what protects m, what silences the source, or protection?
pub fn damage_is_prevented(g: &Game, src: Option<PermId>, m: PermId) -> bool {
    repl::no_damage(g, m)
        || repl::tajic_prevents(g, m)
        || repl::dovin(g, m) // (a spell's damage too; `prot_vs` below covers a permanent's)
        || src.is_some_and(|s| {
            crate::engine::damage::source_prevented(g, Some(s), false)
                || crate::engine::values::protected_from(g, m, crate::engine::values::colors_of(g, s))
                || crate::cardcode::prot_vs(g, m, s)
        })
}

/// does s deal damage with deathtouch, printed or granted?
pub fn has_deathtouch(g: &Game, s: PermId) -> bool {
    g.perm(s).dt || crate::engine::chars::has_keyword(g, s, "deathtouch")
}

/// the toughness creature m has left once the damage marked on it is counted
pub fn toughness_left(g: &Game, m: PermId) -> i32 {
    crate::engine::values::etgh(g, m).saturating_sub(marked(g, m))
}

/// `n` damage from `src` aimed at creature m, a target: when it would destroy it, a removal (`removal_damage`: ward, the
/// owner's protection answers); otherwise ward, and dealt and marked as any damage. Returns the damage dealt, what
/// lifelink reads. Every "n damage to" one creature comes here or to `removal_damage`.
/// `spell`: the spell the damage is part of, if any (a protection may answer the spell itself).
pub fn aimed_damage(
    g: &mut Game,
    actor: PlayerId,
    src: Option<PermId>,
    m: PermId,
    n: i32,
    spell: Option<CardId>,
) -> Res<i32> {
    if crate::engine::damage::is_walker(g, m) {
        return removal_damage(g, actor, src, m, n, spell); // loyalty, not toughness
    }
    let d = creature_damage(g, actor, src, m, n);
    if d <= 0 {
        // (ward triggers on being targeted, whatever becomes of the damage)
        if crate::engine::damage::ward(g, actor, m)? {
            crate::glog!(g, "    the damage to {} is prevented", g.perm(m).name);
        }
        return Ok(0);
    }
    if d >= toughness_left(g, m) || src.is_some_and(|s| has_deathtouch(g, s)) {
        return removal_damage(g, actor, src, m, n, spell);
    }
    if !crate::engine::damage::ward(g, actor, m)? {
        return Ok(0);
    }
    damage_creatures(g, actor, src, &[(m, n)])
}

/// `n` damage from `src` (what is dealt, after prevention and doubling) lands on creature m (CR 120.3): -1/-1 counters
/// from a source with wither or infect, marked damage otherwise. The caller then calls `damaged_creature`
pub fn put_damage(g: &mut Game, src: Option<PermId>, m: PermId, n: i32) {
    match src.filter(|&s| crate::engine::combat::kw(g, s, "wither") || crate::engine::combat::kw(g, s, "infect")) {
        // (the source's controller puts them: their Vorinclex and the like change the number, not the creature's)
        Some(s) => {
            repl::put_counters(g, g.perm(s).owner, m, -n);
        }
        None => mark(g, m, n),
    }
}

/// `n` damage from `src` to creature m, one part of an event whose deaths the caller brings about (a sweeper): has
/// it done m in?
pub fn strike(g: &mut Game, actor: PlayerId, src: Option<PermId>, m: PermId, n: i32) -> Res<bool> {
    let d = chosen_creature_damage(g, actor, src, m, n)?;
    if d <= 0 {
        return Ok(false);
    }
    let deathtouch = src.is_some_and(|s| has_deathtouch(g, s));
    put_damage(g, src, m, d);
    crate::impls::t0_giada::damaged_in_wipe(g, m, d)?;
    crate::impls::smaug::impenetrable_damaged(g, m, d)?;
    Ok(deathtouch || toughness_left(g, m) <= 0)
}

/// what creature m's own card does when it is dealt damage
pub fn damaged_creature(g: &mut Game, m: PermId, n: i32) -> Res {
    crate::impls::t0_giada::damaged(g, m, n)?; // Metropolis Reformer
    crate::impls::smaug::impenetrable_damaged(g, m, n)
}

/// `apply_removal(.., "dmgN")`, returning the damage it dealt to `m` (0 when ward, a protection response or a
/// prevention effect stopped it): what a source with lifelink gains. An indestructible creature survives the damage but
/// takes it.
pub fn removal_damage(
    g: &mut Game,
    actor: PlayerId,
    src: Option<PermId>,
    m: PermId,
    n: i32,
    spell: Option<CardId>,
) -> Res<i32> {
    let prev = g.last_removed.take();
    let outer = (std::mem::replace(&mut g.damage_src, src), std::mem::take(&mut g.damage_dealt));
    let r = crate::engine::removal::apply_removal(g, Some(actor), m, &format!("dmg{n}"), spell);
    let dealt = std::mem::replace(&mut g.damage_dealt, outer.1);
    g.damage_src = outer.0;
    r?;
    if g.last_removed.is_none() {
        g.last_removed = prev;
    }
    Ok(dealt)
}

/// the damage marked on creature m this turn (CR 120.3): it stays until the cleanup step, whatever dealt it, for every
/// combat of the turn
pub fn marked(g: &Game, m: PermId) -> i32 {
    match g.perm(m).data.get(DataKey::Marked) {
        Some(Val::List(v)) if v.len() == 2 && v[0] == Val::Stamp(g.turn_stamp()) => v[1].int() as i32,
        _ => 0,
    }
}

/// mark n more damage on creature m (it wears off with the turn)
pub fn mark(g: &mut Game, m: PermId, n: i32) {
    if n <= 0 {
        return;
    }
    let total = marked(g, m).saturating_add(n);
    let st = g.turn_stamp();
    g.perm_mut(m).data.set(DataKey::Marked, Val::List(vec![Val::Stamp(st), Val::Int(total as i64)]));
}

/// the damage is removed from creature m (it regenerated, or its umbra was destroyed in its place)
pub fn unmark(g: &mut Game, m: PermId) {
    g.perm_mut(m).data.remove(DataKey::Marked);
}

/// Several creatures dealt damage at once, `n` each from actor's `src` (CR 120.3, 704.3): every amount is dealt and kept
/// on its creature first, then those with lethal damage marked die together. Returns the damage dealt, what lifelink
/// reads. Every "damage to each creature" comes here.
pub fn damage_creatures(g: &mut Game, actor: PlayerId, src: Option<PermId>, hits: &[(PermId, i32)]) -> Res<i32> {
    let from: Vec<(Option<PermId>, PermId, i32)> = hits.iter().map(|&(m, n)| (src, m, n)).collect();
    Ok(damage_by_sources(g, actor, &from)?.into_iter().fold(0, i32::saturating_add))
}

/// `damage_creatures` with a source for each amount (several creatures of actor's dealing damage at the same time).
/// Returns what each amount dealt.
pub fn damage_by_sources(g: &mut Game, actor: PlayerId, hits: &[(Option<PermId>, PermId, i32)]) -> Res<Vec<i32>> {
    let mut each = vec![0; hits.len()];
    // (creature, damage dealt to it, was some of it deathtouch)
    let mut dealt: Vec<(PermId, i32, bool)> = vec![];
    for (i, &(src, m, n)) in hits.iter().enumerate() {
        if !g.perm(m).on_bf || g.perm(m).phased || !g.is_creature(m) {
            continue;
        }
        let deathtouch = src.is_some_and(|s| has_deathtouch(g, s));
        let d = chosen_creature_damage(g, actor, src, m, n)?;
        if d > 0 {
            put_damage(g, src, m, d);
            each[i] = d;
            match dealt.iter_mut().find(|x| x.0 == m) {
                Some(x) => (x.1, x.2) = (x.1.saturating_add(d), x.2 || deathtouch),
                None => dealt.push((m, d, deathtouch)),
            }
        }
    }
    for &(m, d, _) in &dealt {
        damaged_creature(g, m, d)?;
    }
    let batch = crate::engine::removal::batch_begin(g);
    g.resolving += 1; // nothing their deaths trigger resolves before all of them have died
    let prev = g.destroyer.replace(actor);
    let r = (|| -> Res {
        for &(m, d, deathtouch) in &dealt {
            if !g.perm(m).on_bf || !(deathtouch || toughness_left(g, m) <= 0) {
                continue;
            }
            // (-1/-1 counters may have left it no toughness: not a destruction, CR 704.5f)
            let cause = if crate::engine::values::etgh(g, m) <= 0 { "sba" } else { "destroy" };
            if (cause == "sba" || !crate::engine::values::indestructible(g, m)) && !crate::engine::damage::dying(g, m) {
                let (name, owner) = (g.perm(m).name, g.perm(m).owner);
                crate::glog!(g, "    {name} ({}) is dealt {d} damage and dies", g.player(owner).name);
            }
            let by = g.destroyer;
            crate::engine::damage::kill(g, m, crate::sym::intern(cause), by, false, false)?;
        }
        Ok(())
    })();
    g.destroyer = prev;
    g.resolving -= 1;
    crate::engine::removal::batch_end(g, batch);
    r?;
    check_state(g)?;
    flush_waiting(g)?;
    Ok(each)
}

/// Several creatures get -n/-n at once, `n` each, until end of turn (`counters`: as -1/-1 counters): all of them are
/// changed first, then those left with no toughness die together (CR 704.3). Every "creatures get -X/-X" comes here.
pub fn shrink_creatures(g: &mut Game, hits: &[(PermId, i32)], counters: bool) -> Res {
    for &(m, n) in hits {
        if !g.perm(m).on_bf || g.perm(m).phased || !g.is_creature(m) || n <= 0 {
            continue;
        }
        if counters {
            repl::put_plus(g, m, -n);
        } else {
            let x = g.perm_mut(m);
            x.eot_pt = (x.eot_pt.0 - n, x.eot_pt.1 - n);
        }
    }
    die_without_toughness(g, &hits.iter().map(|x| x.0).collect::<Vec<_>>())?;
    check_state(g)?;
    flush_waiting(g)
}

/// those of `ms` with toughness 0 or less die, all at once (CR 704.3, 704.5f: indestructible does not save them)
pub fn die_without_toughness(g: &mut Game, ms: &[PermId]) -> Res {
    if crate::engine::damage::look_later(g, ms) {
        return Ok(()); // the damage event under way looks once all of it is dealt
    }
    // (a check inside combat damage or a wipe belongs to that event)
    let opened = g.cur_batch.is_none().then(|| crate::engine::removal::batch_begin(g));
    g.resolving += 1; // nothing their deaths trigger resolves before all of them have died
    let r = (|| -> Res {
        for &m in ms {
            if g.perm(m).on_bf && !g.perm(m).phased && g.is_creature(m) && crate::engine::values::etgh(g, m) <= 0 {
                crate::glog!(g, "    {} has toughness 0 or less and dies", g.perm(m).name);
                crate::engine::zones::die(g, m, "sba")?;
            }
        }
        Ok(())
    })();
    g.resolving -= 1;
    if let Some(prev) = opened {
        crate::engine::removal::batch_end(g, prev);
    }
    r
}

/// what the deaths of a batch triggered resolves now, unless something is still resolving
fn flush_waiting(g: &mut Game) -> Res {
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

/// does the permanent `src` have lifelink now (printed, granted until end of turn or by a static such as Sorin's)?
pub fn has_lifelink(g: &Game, src: PermId) -> bool {
    g.perm(src).lifelink || crate::engine::chars::has_keyword(g, src, "lifelink")
}

/// lifelink (CR 702.15b): the controller of a source with lifelink gains the damage it dealt. Lifelink is read now, as the
/// damage is dealt (CR 113.7a), when the source is still on the battlefield; `ll` is its last known information (read when
/// the ability was activated, CR 702.15c) for a source that has left. Each source and each damage event is its own life gain.
pub fn lifelink(g: &mut Game, src: PermId, ll: bool, dealt: i32) -> Res {
    let ll = if g.perm(src).on_bf && !g.perm(src).phased { has_lifelink(g, src) } else { ll };
    // a source whose damage is all prevented (Old Fat Spider's chapter II) dealt none
    if ll && dealt > 0 && !(!g.unpreventable() && crate::impls::mine::damage_prevented(g, src)) {
        let c = g.perm(src).owner;
        gain(g, c, dealt)?;
    }
    Ok(())
}

/// Lightning, Army of One's Stagger: 2 while damage to player `p` (and their permanents) is doubled, else 1. It lasts
/// until the controller of Lightning's next turn begins, i.e. while their turn count is still what it was on the hit.
pub fn stagger_mult(g: &Game, p: PlayerId) -> i32 {
    match g.player(p).stagger {
        Some((c, t)) if g.player(c).turns == t => 2,
        _ => 1,
    }
}

/// Glacial Chasm prevents all damage to you; The One Ring's protection prevents damage from any source, the controller's own too
pub fn prevents_damage(g: &Game, p: PlayerId, src: Option<PlayerId>) -> bool {
    if g.unpreventable() {
        return false; // Impractical Joke
    }
    if chasm(g, p) {
        return true;
    }
    if crate::impls::bulk_white::damage_shield(g, p) {
        return true; // Ultimate Magic: Holy cast from exile
    }
    if crate::impls::cloud::judgment_shield(g, p, src) {
        return true; // Judgment of Alexander: from sources an opponent controls
    }
    if !g.hooks.is_empty() && hooks::any_prevent_damage(g, p) {
        return true; // Solitary Confinement: all damage to its controller, their own sources' too
    }
    // protection from everything stops damage from every source, our own included (Pestilence, Ancient Tomb)
    g.player(p).ring_prot
}

/// p gains n life. Python's `gain`.
pub fn gain(g: &mut Game, p: PlayerId, n: i32) -> Res {
    let pl = g.player(p);
    if !pl.alive || pl.life_locked {
        return Ok(());
    }
    // the life gain step: Erebos and the "can't gain life" statics, Angel of Vitality, Cleric Class, The Wind Crystal
    let Some(n) = repl::life_gain(g, p, n) else { return Ok(()) };
    let pl = g.player_mut(p);
    pl.life = pl.life.saturating_add(n).clamp(-LIFE_CAP, LIFE_CAP);
    // (recorded with no hooked permanent out too: infusion cards cast later this turn read it)
    let mut first = false;
    if n > 0 {
        let st = g.turn_stamp();
        let pl = g.player_mut(p);
        let before = pl.gained_turn.filter(|x| x.0 == st).map_or(0, |x| x.1);
        first = before == 0;
        pl.gained_turn = Some((st, before.saturating_add(n).min(LIFE_CAP))); // huge gains (Exquisite Blood off doubled damage) stay in range
    }
    if !g.hooks.is_empty() {
        hooks::fire_trigger(g, Event::GainLife, Call::Life { p, n, first })?;
    }
    if n > 0 {
        // --- Tiers 4/5 (heliod-zur): the compiled "whenever you gain life" triggers
        crate::dsl::fire(g, "gain_life", crate::dsl::Fired { player: Some(p), ..Default::default() })?;
    }
    Ok(())
}

/// does a living player meet a way to lose the game? Cheap: asked after every action of the AI's, so that such a
/// player has lost before anything more is done (the rest of `check_state` runs as things resolve)
pub(crate) fn someone_is_losing(g: &Game) -> bool {
    g.players.iter().any(|p| {
        p.alive
            && (p.life <= 0
                || p.decked
                || p.poison >= 10
                || p.cmd_dmg.iter().chain(p.cmd2_dmg.iter()).any(|&d| d >= 21))
    })
}

/// State-based checks: lands that entered without their enter effects, then each player at 0 life, decked, with 21
/// commander damage from one commander or 10 poison is out; the last player standing wins. Python's `check_state`.
pub fn check_state(g: &mut Game) -> Res {
    if g.over {
        return Ok(());
    }
    g.tick()?;
    if let Some(e) = g.dmg_event.as_mut() {
        e.skipped = true; // nothing is looked at until all of the event's damage is dealt (`removal::at_once`)
        return Ok(());
    }
    if !g.hooks.is_empty() {
        hooks::fire_sba(g)?;
    }
    for i in 0..g.players.len() {
        let q = PlayerId(i as u8);
        if g.player(q).alive && g.player(q).lands.iter().any(|&l| !g.perm(l).data.truthy(crate::state::DataKey::In)) {
            crate::engine::zones::lands_entered(g, q)?; // a land put onto the battlefield without landfall's path
        }
    }
    crate::impls::kr_weaponry::end_expired(g); // Thran Weaponry: a pump whose source untapped, left or phased out ends
    sba_toughness(g)?;
    sba_legend(g)?;
    sba_moon_saga(g)?;
    if !g.auras.is_empty() {
        crate::impls::common::sba_land_auras(g)?;
    }
    if g.over {
        return Ok(());
    }
    for i in 0..g.players.len() {
        let dying = dying(g, PlayerId(i as u8));
        if dying
            && crate::impls::t6_plans::is_t6(g, PlayerId(i as u8))
            && !crate::impls::t6_stax::grace_active(g, PlayerId(i as u8))
            && !crate::impls::t0_giada::cant_lose(g, PlayerId(i as u8))
        {
            crate::ai::t6_table::grace_save(g, PlayerId(i as u8))?; // Angel's Grace, if it holds one and {W} is open
        }
        if dying
            && !crate::impls::t0_giada::cant_lose(g, PlayerId(i as u8))
            && !crate::impls::t6_stax::grace_active(g, PlayerId(i as u8))
        {
            eliminate(g, PlayerId(i as u8));
        }
        // 704.5b asks about draws since the last check: a player it did not take out has that draw behind them
        if g.players[i].alive {
            g.players[i].decked = false;
        }
    }
    if g.players.iter().any(|q| !q.alive) {
        crate::engine::control::drop_orphans(g)?;
    }
    // the monarch left the game: the player whose turn it is becomes the monarch; if that player has left too, the next
    // one in turn order
    if let Some(m) = g.monarch.filter(|&m| !g.player(m).alive) {
        let from = g.active.unwrap_or(m);
        let next = Some(from).filter(|&a| g.player(a).alive).or_else(|| g.after(from).find(|&q| g.player(q).alive));
        if let Some(n) = next {
            crate::cardcode::become_monarch(g, n)?;
        }
    }
    let alive: Vec<PlayerId> = g.players.iter().filter(|q| q.alive).map(|q| q.id).collect();
    if alive.len() <= 1 && !g.goldfish {
        g.over = true;
        g.winner = alive.first().copied();
        if g.wintype.is_none() {
            g.wintype = Some("damage");
        }
    }
    Ok(())
}

/// does p meet a condition of 704.5 that loses the game (life, a draw from an empty library, commander damage, poison)?
pub(crate) fn dying(g: &Game, p: PlayerId) -> bool {
    let pl = g.player(p);
    pl.alive
        && ((pl.life <= 0 && !crate::impls::tymna_cards::unlife(g, p))
            || pl.decked
            || pl.cmd_dmg.iter().chain(pl.cmd2_dmg.iter()).any(|&d| d >= 21)
            || pl.poison >= 10)
}

/// has creature m lethal damage marked on it (CR 704.5g)?
fn lethal_marks(g: &Game, m: PermId) -> bool {
    let n = marked(g, m);
    n > 0 && n >= crate::engine::values::etgh(g, m) && !crate::engine::values::indestructible(g, m)
}

/// 704.5f: a creature with toughness 0 or less is put into its owner's graveyard, at every check (not only as it
/// enters). `die(.., "sba")` ignores indestructible and regeneration. Cheap: the full `etgh` runs only for a creature
/// whose stored toughness (base + counters + until-end-of-turn bonus) is below 6, since static effects shift it by
/// a few points at most. An Army (amass) is made as a 0/0 and gets its counters afterwards, so the one still being made
/// is skipped.
fn sba_toughness(g: &mut Game) -> Res {
    // every player's doomed creatures die at the same time (704.3)
    let doomed: Vec<_> = g
        .players
        .iter()
        .filter(|q| q.alive)
        // (a creature land is listed in `lands`; a token one in both)
        .flat_map(|q| q.perms.iter().chain(q.lands.iter().filter(|l| !q.perms.contains(l))).copied())
        .filter(|&m| {
            let x = g.perm(m);
            // (the Army an amass is still making has no counters yet)
            if !x.on_bf || x.phased || g.amassing == Some(m) || !g.is_creature(m) {
                return false;
            }
            // damage marked and now lethal (its toughness fell after it was dealt); a resolving effect or damage step
            // finishes first
            ((x.tgh + x.plus + x.eot_pt.1 < 6 || x.eot_switch || x.eot_base.is_some())
                && crate::engine::values::etgh(g, m) <= 0)
                || (g.resolving == 0 && lethal_marks(g, m))
        })
        .collect();
    if doomed.is_empty() {
        return Ok(());
    }
    // (a check inside combat damage or a wipe belongs to that event)
    let opened = g.cur_batch.is_none().then(|| crate::engine::removal::batch_begin(g));
    g.resolving += 1; // nothing their deaths trigger resolves before all of them have died
    let r = (|| -> Res {
        for m in doomed {
            if g.perm(m).on_bf {
                if crate::engine::values::etgh(g, m) <= 0 {
                    crate::glog!(g, "    {} has toughness 0 or less and dies", g.perm(m).name);
                    crate::engine::zones::die(g, m, "sba")?;
                } else {
                    crate::glog!(g, "    {} has lethal damage marked on it and dies", g.perm(m).name);
                    crate::engine::zones::die(g, m, "destroy")?;
                }
            }
        }
        Ok(())
    })();
    g.resolving -= 1;
    if let Some(prev) = opened {
        crate::engine::removal::batch_end(g, prev);
    }
    r?;
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

/// 704.5j, the legend rule: a player who controls two or more legendary permanents with the same name chooses one and
/// puts the rest into their owners' graveyards (not destruction: indestructible does not help; `die(.., "sba")`).
/// Legendary-ness reads `mine::is_legendary` (copy exceptions: a Helm of the Host token is not legendary). The AI
/// keeps the better one: untapped, equipped, with counters, the real card over a token copy, then the older one
/// (not `pval`: a token copy of a card has no card to value). A token copy marked to be sacrificed at the next end step
/// (The Fire Crystal's, `DataKey::CopySac`) never beats the card: the AI keeps the one that stays; nor does a Cursed Mirror
/// that is a copy (`exc.revert_to`: it is the Mirror again next turn, and the card it copies would be lost with it).
/// Cheap: a player with fewer than two permanents is skipped, and names are compared only among legendary ones.
fn sba_legend(g: &mut Game) -> Res {
    for i in 0..g.players.len() {
        if g.players[i].flag_turn.get("hall_no_legend") == Some(&g.turn_stamp()) {
            continue;
        }
        // a land that is a copy (a person's Mirage Mirror), or one its controller does not own (a stolen land), can
        // duplicate a legendary land: lands count only then
        let own = g.players[i].id;
        let copies = g.players[i].lands.iter().any(|&l| g.perm(l).phys.is_some() || g.perm(l).orig != own);
        let n_lands = if copies { g.players[i].lands.len() } else { 0 };
        if !g.players[i].alive || g.players[i].perms.len() + n_lands < 2 {
            continue;
        }
        let leg: Vec<_> = g.players[i]
            .perms
            .iter()
            .chain(g.players[i].lands.iter().take(n_lands))
            .copied()
            .filter(|&m| {
                let x = g.perm(m);
                x.on_bf && !x.phased && crate::cardcode::is_legendary(g, m)
            })
            .collect();
        if leg.len() < 2 {
            continue;
        }
        let mut done: Vec<crate::sym::Sym> = vec![];
        for &m in &leg {
            let name = g.perm(m).name;
            if done.contains(&name) {
                continue;
            }
            let same: Vec<_> = leg.iter().copied().filter(|&n| g.perm(n).name == name && g.perm(n).on_bf).collect();
            if same.len() < 2 {
                continue;
            }
            done.push(name);
            let score = |n: crate::ids::PermId| -> f64 {
                let x = g.perm(n);
                let gear = g.players[i].perms.iter().filter(|&&e| g.perm(e).attached == Some(n)).count();
                crate::engine::values::epow(g, n) as f64 * 0.25
                    + if x.tapped { 0.0 } else { 2.0 }
                    + 1.5 * gear as f64
                    + 0.5 * x.plus.max(0) as f64
                    + if x.token { 0.0 } else { 0.25 }
                    - if x.data.truthy(crate::state::DataKey::CopySac) { 10.0 } else { 0.0 }
                    - if x.exc.revert_to.is_some() || x.phys.is_some() { 10.0 } else { 0.0 } // a Cursed Mirror that is a copy: the card is the real one
                    - x.born as f64 * 1e-6
            };
            let pid = g.players[i].id;
            let keep = if crate::human::is_human(g, pid) {
                // practice mode: the person chooses which one to keep
                let labels: Vec<String> = same
                    .iter()
                    .map(|&n| crate::human::legal::describe_target(g, pid, crate::human::Target::Perm(n)))
                    .collect();
                let prompt = format!("The legend rule: you control two or more {name}. Which one do you keep?");
                same[crate::human::choices::choose_one(g, pid, "choose", &prompt, &labels)?]
            } else {
                same.iter().copied().fold(same[0], |b, n| if score(n) > score(b) { n } else { b })
            };
            for n in same {
                if n != keep && g.perm(n).on_bf {
                    crate::glog!(
                        g,
                        "    legend rule: {} keeps one {}, the other goes to the graveyard",
                        g.players[i].name,
                        g.perm(n).name
                    );
                    if g.players[i].lands.contains(&n) {
                        // a land (a Mirage Mirror that copies one): the card that is really there goes to the graveyard
                        crate::engine::turn::remove_land(g, pid, n, Some(crate::engine::zones::Zone::Gy));
                        g.bf_ver += 1;
                    } else {
                        crate::engine::zones::die(g, n, "sba")?;
                    }
                }
            }
        }
    }
    Ok(())
}

/// 704.5s with Blood Moon: a Saga land (Urza's Saga) loses its chapter abilities (it is a Mountain now) but keeps the
/// Saga subtype, so its final chapter number is 0 and its lore counters are at least that: it is sacrificed.
fn sba_moon_saga(g: &mut Game) -> Res {
    for i in 0..g.players.len() {
        if g.players[i].sagas.is_empty() {
            continue;
        }
        let p = PlayerId(i as u8);
        for (l, _) in g.players[i].sagas.clone() {
            if g.players[i].lands.contains(&l) && crate::engine::mana::moon_land(g, l) {
                let n = &g.db.get(g.perm(l).card()).name;
                crate::glog!(g, "    {} has no chapter abilities under Blood Moon and is sacrificed", n);
                crate::impls::lands::sac_land(g, p, l)?;
                g.players[i].sagas.retain(|x| x.0 != l);
            }
        }
    }
    Ok(())
}

/// p is out of the game: its permanents leave with it. Python's `eliminate`.
pub fn eliminate(g: &mut Game, p: PlayerId) {
    let round = g.round;
    let pl = g.player_mut(p);
    pl.alive = false;
    pl.killer = pl.last_src;
    pl.death_kind = if pl.cmd_dmg.iter().chain(pl.cmd2_dmg.iter()).any(|&d| d >= 21) {
        "commander damage"
    } else if pl.decked {
        "decked"
    } else if pl.poison >= 10 && pl.life > 0 {
        "poison" // ten poison counters, life left: the scorecard's poison wins read this (they were the last life loss)
    } else {
        pl.last_kind
    };
    let (killer, kind) = (pl.killer, pl.death_kind);
    pl.stats.insert("elim_round", round as i64);
    if let Some(k) = killer.filter(|&k| k != p) {
        g.player_mut(k).stat(intern(&format!("kills_{kind}")), 1);
    }
    g.elim.push((p, round));
    crate::glog!(
        g,
        "*** {} is eliminated (life {}) by {}",
        g.player(p).name,
        g.player(p).life,
        killer.map_or("?", |k| g.player(k).name)
    );
    if !g.control_links.is_empty() {
        crate::engine::control::end_links(g);
    }
    crate::engine::control::leave_game(g, p);
    if g.garland {
        crate::cardcode::garland_check(g); // Garland's steals from (or owned by) p end
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::table;

    #[test]
    fn damage_and_life_loss_and_elimination() {
        let mut g = table(&["sauron", "cloud"]);
        let (s, v) = (PlayerId(0), PlayerId(1));
        lose_life(&mut g, v, 5, Some(s), "burn", None).unwrap();
        assert_eq!(g.player(v).life, 35);
        assert_eq!(g.player(v).last_src, Some(s));
        assert_eq!(g.player(s).stats["dmgk_burn"], 5);
        assert_eq!(g.player(v).lost_turn.unwrap().1, 5);
        gain(&mut g, v, 3).unwrap();
        assert_eq!(g.player(v).life, 38);
        g.player_mut(v).life_locked = true; // Teferi's Protection: life can't change
        lose_life(&mut g, v, 10, Some(s), "burn", None).unwrap();
        assert_eq!(g.player(v).life, 38);
        g.player_mut(v).life_locked = false;
        lose_life(&mut g, v, 38, Some(s), "drain", None).unwrap();
        check_state(&mut g).unwrap();
        assert!(!g.player(v).alive && g.over && g.winner == Some(s));
        assert_eq!((g.player(v).killer, g.player(v).death_kind), (Some(s), "drain"));
        assert_eq!(g.player(s).stats["kills_drain"], 1);
    }

    #[test]
    fn commander_damage_and_poison_eliminate() {
        let mut g = table(&["sauron", "cloud", "seph"]);
        g.player_mut(PlayerId(1)).cmd_dmg[0] = 21;
        g.player_mut(PlayerId(2)).poison = 10;
        check_state(&mut g).unwrap();
        assert!(!g.player(PlayerId(1)).alive && !g.player(PlayerId(2)).alive);
        assert_eq!(g.player(PlayerId(1)).death_kind, "commander damage");
        assert_eq!(g.winner, Some(PlayerId(0)));
    }

    #[test]
    fn the_one_rings_protection_stops_damage_from_every_source() {
        let mut g = table(&["sauron", "cloud"]);
        let (s, v) = (PlayerId(0), PlayerId(1));
        g.player_mut(v).ring_prot = true;
        lose_life(&mut g, v, 4, Some(s), "combat", None).unwrap();
        assert_eq!(g.player(v).life, 40);
        lose_life(&mut g, v, 4, Some(s), "drain", None).unwrap(); // life loss, not damage
        assert_eq!(g.player(v).life, 36);
        lose_life(&mut g, v, 2, Some(v), "other", Some(true)).unwrap(); // its own Ancient Tomb: damage, so prevented too
        assert_eq!(g.player(v).life, 36);
        lose_life(&mut g, v, 1, Some(v), "burn", None).unwrap(); // its own Pestilence
        assert_eq!(g.player(v).life, 36);
        lose_life(&mut g, v, 2, Some(v), "other", Some(false)).unwrap(); // paying life is not damage
        assert_eq!(g.player(v).life, 34);
    }
}
