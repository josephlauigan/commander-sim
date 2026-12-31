//! Tier 6 "stax" batch: the stax and Silence-effect cards of JD's Dack, Kraum & Tymna and Sisay decks that the compiled
//! Oracle text and the engine's tags don't cover (rust/agents/archive/t6-batches.md). Cards only: no engine file is
//! touched, so
//! what needs the shared engine (a player-level "can't cast spells" check, split second, a kicker choice, "can't lose",
//! enters tapped for opponents, a counter-on-cast hook) is written as a plain `pub fn` the engine can call later and
//! listed in rust/agents/engine-needs-stax.md. Each card's doc comment says how it is modeled and what is left out.
//!
//! - Silence, Orim's Chant, Mandate of Peace: the target player(s) get the engine's player cast lock
//!   (`engine::cast::lock_this_turn`, `LockKind::AllSpells`).
//! - Orim's Chant also sets `stax_no_attack` when kicked (`attack_lock`).
//! - Angel's Grace: the turn flag `grace_active`.

use crate::cards::CardDb;
use crate::engine::cast::{casts_this_turn, lock_this_turn};
use crate::engine::life::{gain, lose_life};
use crate::engine::mana::{can_pay, pay, total_mana};
use crate::engine::stack::trigger_window;
use crate::engine::values::is_artifact_perm as is_artifact;
use crate::engine::zones::max_by;
use crate::flow::Res;
use crate::hooks::{Event, Registry, Src};
use crate::ids::PermId;
use crate::ids::{CardId, PlayerId};
use crate::state::{Ctx, Game};
use crate::state::{DataKey, LockKind, Val};
use crate::sym::{Sym, intern};

fn pname(g: &Game, p: PlayerId) -> Sym {
    g.player(p).name
}

fn set_flag(g: &mut Game, p: PlayerId, key: &str) {
    let stamp = g.turn_stamp();
    g.player_mut(p).flag_turn.insert(intern(key), stamp);
}

fn flag_now(g: &Game, p: PlayerId, key: &str) -> bool {
    g.player(p).flag_turn.get(intern(key)) == Some(&g.turn_stamp())
}

fn never_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    0
}

// ================================================================== Silence effects
/// p can't cast spells this turn (Silence, Orim's Chant, Mandate of Peace): the engine's player cast lock
fn lock_player(g: &mut Game, p: PlayerId) {
    lock_this_turn(g, p, LockKind::AllSpells);
}

/// **Silence** ({W} instant): your opponents can't cast spells this turn (`LockKind::AllSpells` on each, so a flash
/// creature is refused too). The AI never casts it (priority 0): when it wins a combo turn is the deck plan's call.
fn silence_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    for q in g.opps(p).collect::<Vec<_>>() {
        lock_player(g, q);
    }
    crate::glog!(g, "    {}'s opponents can't cast spells this turn (Silence)", pname(g, p));
    Ok("gy")
}

/// the turn flag a kicked Orim's Chant sets on its caster: creatures can't attack this turn (the engine's attack
/// declaration returns no attackers for anyone while it is set: `combat::combat`)
pub fn attack_lock(g: &Game) -> bool {
    g.players.iter().any(|q| flag_now(g, q.id, "stax_no_attack"))
}

/// **Orim's Chant** ({W} instant, kicker {W}): target player can't cast spells this turn; if kicked, creatures can't
/// attack this turn. The target is the face the spell was aimed at, else the opponent with the most cards in hand.
/// Kicked (`ctx.kicks`: a person is asked, human/specs.rs), it sets the turn flag `attack_lock`, which `combat::combat`
/// reads: no attackers this turn. Its priority is 0: the AI casts it unkicked, before a winning line
/// (`t6_table::protect_before_go`).
fn chant_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let opps = crate::engine::choice::target_opps(g, p);
    // the player it was aimed at, if still a legal target (a spell aimed at yourself stays so)
    let white = crate::cards::Colors::from_letters("W");
    let target = match ctx.face {
        Some(q) => Some(q).filter(|&q| crate::engine::values::may_target_player(g, p, q, white)),
        None => max_by(&opps, |o| g.player(o).hand.len() as f64),
    };
    if let Some(t) = target {
        lock_player(g, t);
        crate::glog!(g, "    {} can't cast spells this turn (Orim's Chant)", pname(g, t));
    }
    if ctx.kicks > 0 {
        set_flag(g, p, "stax_no_attack");
        crate::glog!(g, "    creatures can't attack this turn (kicked Orim's Chant)");
    }
    Ok("gy")
}

// ================================================================== Mandate of Peace
/// is it combat (creatures are attacking), the only time Mandate of Peace may be cast; for the engine's cast check
/// and the AI once either offers it
pub fn in_combat_now(g: &Game) -> bool {
    !g.in_combat.is_empty()
}

/// **Mandate of Peace** ({1}{W} instant, only during combat): your opponents can't cast spells this turn; end the
/// combat phase. The lock is real; ending the combat phase is real (`Game::end_combat`: the
/// engine skips the rest of that combat, attackers and blockers leave combat, no damage; later additional combat
/// phases still happen); "cast only during combat" is not enforced
/// by the engine for a card in hand (`in_combat_now` says when). The AI never casts it (priority 0).
fn mandate_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    for q in g.opps(p).collect::<Vec<_>>() {
        lock_player(g, q);
    }
    if !g.in_combat.is_empty() {
        g.end_combat = true;
    }
    crate::glog!(g, "    {}'s opponents can't cast spells and combat ends (Mandate of Peace)", pname(g, p));
    Ok("gy")
}

// ================================================================== Angel's Grace
/// Angel's Grace is in force for p this turn: p can't lose the game and p's opponents can't win it (the engine's
/// `check_state` should skip eliminating p, as it does for Herald of Eternal Dawn via `t0_giada::cant_lose`)
pub fn grace_active(g: &Game, p: PlayerId) -> bool {
    flag_now(g, p, "stax_grace")
}

/// life total after damage under Angel's Grace: damage that would reduce p's life total to less than 1 reduces it to 1
/// instead (the engine's `lose_life` for damage should clamp with this)
pub fn grace_floor(g: &Game, p: PlayerId, life_after: i32) -> i32 {
    if grace_active(g, p) { life_after.max(1) } else { life_after }
}

/// **Angel's Grace** ({W} instant, split second): you can't lose the game this turn, your opponents can't win this
/// turn, and damage can't take you below 1 life this turn. Split second is real (the card's keyword: `cast::split_second_up`). Resolving it sets the turn flag
/// `grace_active`, which `check_state`, `zones::last_chance` and `life::lose_life` (the damage floor) read
/// (card-models-3). The AI casts it only when it would lose (`ai::t6_table::grace_save`; priority 0 otherwise).
fn grace_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    set_flag(g, p, "stax_grace");
    crate::glog!(g, "    {} can't lose the game this turn (Angel's Grace)", pname(g, p));
    Ok("gy")
}

// ================================================================== Blind Obedience
fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

/// **Blind Obedience** ({1}{W} enchantment): extort, and artifacts and creatures your opponents control enter tapped.
/// Extort: whenever its controller casts a spell they may pay {W/B}; if they do, each opponent loses 1 life and they
/// gain that much (the AI pays when it has spare mana, the rule Crypt Ghast's extort uses in `partials.rs`; each
/// Blind Obedience triggers separately).
///
/// Artifacts and creatures your opponents control enter tapped: the `enters_tapped` replacement slot (engine/hooks.rs
/// `enters_tapped`), asked as the permanent is created, so an enters trigger already sees it tapped; a Treasure (a counter on
/// the player) comes in tapped too (Food and Clue need no {T} to be sacrificed for value, so they aren't tracked).
fn obedience_tapped(g: &Game, src: Src, p: PlayerId, m: Option<PermId>) -> bool {
    if p == owner(g, src) {
        return false;
    }
    m.is_none_or(|m| m != src && (g.is_creature(m) || is_artifact(g, m)))
}

/// extort: pay {W/B} (white if it can, else black) when casting a spell with spare mana
fn obedience_extort(g: &mut Game, src: Src, caster: PlayerId, _c: CardId) -> Res {
    if caster != owner(g, src) || g.perm(src).phased || !g.perm(src).on_bf {
        return Ok(());
    }
    let person = crate::human::is_human(g, caster);
    let hybrid = |g: &Game| -> Option<&'static str> {
        if person {
            ["W", "B"].into_iter().find(|c| crate::human::defense::can_pay(g, caster, 0, c))
        } else if total_mana(g, caster, false) < 3 {
            None
        } else if can_pay(g, caster, 0, "W", false) {
            Some("W")
        } else if can_pay(g, caster, 0, "B", false) {
            Some("B")
        } else {
            None
        }
    };
    if hybrid(g).is_none() || !trigger_window(g, caster, Some(src), "extort", None)? {
        return Ok(());
    }
    let Some(sym) = hybrid(g) else { return Ok(()) };
    if person {
        if !crate::human::defense::may_pay(g, caster, 0, sym, "extort", "Extort: pay {W/B}?")? {
            return Ok(());
        }
    } else if !pay(g, caster, 0, sym, false)? {
        return Ok(());
    }
    let mut n = 0;
    for q in g.opps(caster).collect::<Vec<_>>() {
        lose_life(g, q, 1, Some(caster), intern("drain"), None)?;
        n += 1;
    }
    gain(g, caster, n)?;
    Ok(())
}

// ================================================================== Damping Sphere
/// is `src` the Damping Sphere that counts: with two out, the land rule applies once (it is one replacement,
/// "produces {C} instead", not two reductions), so only the earliest one acts
fn first_sphere(g: &Game, src: Src) -> bool {
    !g.players.iter().any(|q| {
        q.perms.iter().any(|&m| {
            let x = g.perm(m);
            m.0 < src.0 && x.on_bf && !x.phased && x.cd.is_some_and(|c| &*g.db.get(c).name == "Damping Sphere")
        })
    })
}

/// **Damping Sphere** ({2} artifact): a land tapped for two or more mana produces {C} instead of any other type and
/// amount; each spell a player casts costs {1} more for each other spell that player has cast this turn.
/// This is the land half: the engine asks `land_colorless` for a land making two or more mana (after every bonus
/// to it), and that land makes one {C}.
fn sphere_land(g: &Game, src: Src, _p: PlayerId, _l: crate::ids::PermId, _n: u32) -> bool {
    g.perm(src).on_bf && first_sphere(g, src)
}

/// Damping Sphere's cost half (exact): each spell costs {1} more for each other spell its caster has cast this turn,
/// for every player, the Sphere's controller included; lands are not spells
fn sphere_cost(g: &Game, _src: Src, caster: PlayerId, c: CardId) -> i32 {
    if g.db.get(c).land { 0 } else { casts_this_turn(g, caster) }
}

// ================================================================== Pithing Needle
/// the card name a Pithing Needle was set to as it entered (`DataKey::Imprint` holds the named card), if it named one
pub fn needle_name(g: &Game, m: PermId) -> Option<CardId> {
    match g.perm(m).data.get(DataKey::Imprint) {
        Some(Val::Card(c)) => Some(*c),
        _ => None,
    }
}

/// do the activated abilities of sources named `name` stop (not mana abilities): a Pithing Needle on the battlefield
/// names it. For the engine's ability checks (`engine-needs-stax.md`); `values::stopped` is the Flute's check and also
/// taxes spells, so it can't just be extended.
pub fn needle_stops(g: &Game, name: &str) -> bool {
    g.players.iter().any(|q| {
        q.perms.iter().any(|&m| {
            let x = g.perm(m);
            x.on_bf
                && !x.phased
                && !x.neutered
                // --- Tiers 4/5 (winota): Phyrexian Revoker names a card as the Needle does
                && x.cd.is_some_and(|c| matches!(&*g.db.get(c).name, "Pithing Needle" | "Phyrexian Revoker"))
                && needle_name(g, m).is_some_and(|c| &*g.db.get(c).name == name)
        })
    })
}

/// **Pithing Needle** ({1} artifact): as it enters, choose a card name; activated abilities of sources with that name
/// can't be activated unless they're mana abilities. The AI names what Disruptor Flute would name (`flute_pick`: the
/// opposing commander or engine permanent that hurts most). Partial: the name is chosen and kept (`needle_name`), and
/// `needle_stops` answers the rule, but the engine's activation checks don't ask it yet (engine-needs-stax.md).
fn needle_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if crate::human::is_human(g, o) {
        // the person names the card
        if let Some(name) = crate::human::karn::name_for_needle(g, o)? {
            g.perm_mut(src).data.set(DataKey::Imprint, Val::Card(name));
            crate::glog!(g, "    Pithing Needle names {}", g.db.get(name).name);
        }
        return Ok(());
    }
    if let Some((name, _)) = crate::ai::decks::flute_pick(g, o) {
        g.perm_mut(src).data.set(DataKey::Imprint, Val::Card(name));
        crate::glog!(g, "    Pithing Needle names {}", g.db.get(name).name);
    }
    Ok(())
}

// ================================================================== Chalice of the Void
/// the most X the AI casts Chalice of the Void for: three (it stops Sol Ring and the Moxen at one, the usual cEDH
/// setting; two and three catch the decks that live there)
const CHALICE_MAX_X: i32 = 3;

/// the charge counters on a Chalice (`DataKey::Charge`)
pub fn chalice_counters(g: &Game, m: PermId) -> i32 {
    g.perm(m).data.int(DataKey::Charge) as i32
}

/// The X the AI casts p's Chalice for, 1 to 3 as the mana allows: the one that hits the most nonland cards still to
/// come (hand and library) in the opponents' decks, less the same count in its own. X = 0 (which stops mana value 0:
/// the Moxen, Lotus Petal) only when every X from 1 up would hurt p more than the table; `None` when it can pay for
/// none of them (the card is then not cast). What it can pay is what the cost pipeline charges, reducers and taxes
/// included (`brain::max_x_upto`, which prices with `cost_of_x`, so there is no loop through `cost_of`).
pub fn chalice_x(g: &Game, p: PlayerId) -> Option<i32> {
    let c = g.db.id("Chalice of the Void")?;
    let afford = crate::ai::brain::max_x_upto(g, p, c, 2, false, CHALICE_MAX_X);
    if afford < 1 {
        return None; // (before the library scan: this runs on every price check of the card)
    }
    // one pass over each seat's hand and library: how many nonland cards of mana value 0 to CHALICE_MAX_X it holds
    let tally = |q: PlayerId| {
        let pl = g.player(q);
        let mut n = [0i32; CHALICE_MAX_X as usize + 1];
        for &c in pl.hand.iter().chain(pl.library.iter()) {
            let d = g.db.get(c);
            if !d.land && (d.cmc as usize) < n.len() {
                n[d.cmc as usize] += 1;
            }
        }
        n
    };
    let (own, opps): (_, Vec<_>) = (tally(p), g.opps(p).map(tally).collect());
    let score = |x: i32| opps.iter().map(|n| n[x as usize]).sum::<i32>() - own[x as usize];
    let best = (1..=afford).max_by_key(|&x| (score(x), -x))?;
    Some(if score(0) > score(best).max(0) { 0 } else { best })
}

/// the X the AI casts Chalice of the Void for ({X}{X}, the data has no mana cost for it), priced by `cost_of`
fn chalice_auto_x(g: &Game, p: PlayerId, _c: CardId) -> Option<i32> {
    chalice_x(g, p)
}

/// enters with X charge counters, X being the X it was cast with (`DataKey::CastX`, set as it enters: a cost increase is
/// not X)
fn chalice_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        let x = g.perm(src).data.int(DataKey::CastX);
        g.perm_mut(src).data.set(DataKey::Charge, Val::Int(x));
        crate::glog!(g, "    Chalice of the Void enters with {} charge counter(s)", x);
    }
    Ok(())
}

/// **Chalice of the Void** ({X}{X} artifact): enters with X charge counters; whenever a player casts a spell with
/// mana value equal to the number of charge counters, counter that spell (the `cast_counter` slot: the spell is cast,
/// its triggers happen, it goes to its owner's graveyard; any player's, free alternative costs too). The AI chooses X
/// in `chalice_x` and the card costs twice it; the counters are that X, recorded with the cast (`Ctx::x`, then
/// `DataKey::CastX`).
fn chalice_counter(g: &Game, src: Src, _p: PlayerId, c: CardId, _ctx: &Ctx) -> bool {
    let d = g.db.get(c);
    g.perm(src).on_bf && !d.land && d.cmc as i32 == chalice_counters(g, src)
}

// ================================================================== Void Mirror
/// **Void Mirror** ({2} artifact): whenever a player casts a spell, if no coloured mana was spent to cast it, counter
/// that spell. The `cast_counter` slot reads the mana actually spent (`Ctx::mana_colored`): a spell paid from Ancient
/// Tomb and Sol Ring mana or cast for free (a Mox, a free alternative cost) is countered; the payment the engine
/// picks decides a generic cost paid from a mix of colourless and coloured sources.
fn mirror_counter(g: &Game, src: Src, _p: PlayerId, c: CardId, ctx: &Ctx) -> bool {
    g.perm(src).on_bf && !g.db.get(c).land && !ctx.mana_colored
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, "Silence")?;
    c.resolve = Some(silence_resolve);
    c.prio = Some(never_prio);
    let c = r.card(db, "Orim's Chant")?;
    c.resolve = Some(chant_resolve);
    c.prio = Some(never_prio);
    let c = r.card(db, "Mandate of Peace")?;
    c.resolve = Some(mandate_resolve);
    c.prio = Some(never_prio);
    let c = r.card(db, "Angel's Grace")?;
    c.resolve = Some(grace_resolve);
    c.prio = Some(never_prio);
    let c = r.card(db, "Blind Obedience")?;
    c.enters_tapped = Some(obedience_tapped);
    c.cast = Some(obedience_extort);
    let c = r.card(db, "Damping Sphere")?;
    c.land_colorless = Some(sphere_land);
    c.cost = Some(sphere_cost);
    let c = r.card(db, "Pithing Needle")?;
    c.etb = Some(needle_etb);
    *c = c.at_once(Event::Etb);
    let c = r.card(db, "Chalice of the Void")?;
    c.etb = Some(chalice_etb);
    *c = c.at_once(Event::Etb);
    c.cast_counter = Some(chalice_counter);
    c.auto_x = Some(chalice_auto_x);
    r.card(db, "Void Mirror")?.cast_counter = Some(mirror_counter);
    Ok(())
}
