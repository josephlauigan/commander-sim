//! Tier 6 batch `redirects`: the redirect spells, the damage / removal instants and the small white and green
//! instants (rust/agents/archive/t6-batches.md). Cards only: no engine file is touched, so what needs the engine
//! (answering a
//! spell or ability on the stack, alternative costs, "can't cast" locks, flash for a creature card) is written as a
//! plain `pub fn` the engine can call later, and listed in rust/agents/engine-needs-redirects.md.
//!
//! - Redirect Lightning, Ricochet Trap, Untimely Malfunction (redirect mode): `redirect_removal`, the same response
//!   as Deflecting Swat / Return the Favor in `mine.rs`, plus `redirect_spell` for a spell on the stack.

use crate::cards::CardDb;
use crate::engine::life::lose_life;
use crate::engine::mana::{can_pay, can_pay_spell, pay, pay_spell};
use crate::engine::removal::apply_removal;
use crate::engine::values::{epow, etgh};
use crate::engine::values::{pval, untargetable};
use crate::engine::zones::max_by;
use crate::flow::Res;
use crate::hooks::{Opt, Registry, Src};
use crate::human::Target;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Ctx;
use crate::state::Game;
use crate::state::StackKind;
use crate::sym::Sym;

fn cname(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

fn pname(g: &Game, p: PlayerId) -> Sym {
    g.player(p).name
}

fn remove_card(v: &mut Vec<CardId>, c: CardId) {
    if let Some(i) = v.iter().position(|&x| x == c) {
        v.remove(i);
    }
}

/// p casts `card` from the hand as a response: the cast is counted (storm, magecraft, cast triggers), the spell gets
/// its window and the card goes to the graveyard; the cost was paid by the caller. True if it resolves for p
fn cast_from_hand(g: &mut Game, p: PlayerId, card: CardId) -> Res<bool> {
    remove_card(&mut g.player_mut(p).hand, card);
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.cast_names.insert(card);
    pl.stat("spells_cast", 1);
    let Some((who, now)) = crate::engine::stack::cast_window(g, p, card, "hand", Ctx::default(), 6.0, vec![])? else {
        return Ok(false);
    };
    if who != p {
        crate::engine::cast::resolve(g, who, card, &now, crate::sym::intern("copy"))?;
    }
    g.player_mut(p).gy.push(card);
    Ok(who == p)
}

// ================================================================== redirecting removal
/// the permanents of `actor` a redirected spell of this kind may be aimed at (a damage spell needs a creature)
fn redirect_targets(g: &Game, actor: PlayerId, kind: &str, not: PermId) -> Vec<PermId> {
    g.player(actor)
        .perms
        .iter()
        .copied()
        .filter(|&x| {
            x != not
                && g.perm(x).on_bf
                && !g.perm(x).phased
                && !untargetable(g, x)
                && (g.is_creature(x) || !kind.starts_with("dmg"))
        })
        .collect()
}

/// Redirect Lightning's additional cost: how p pays "5 life or {2}". True = the life. The AI pays the mana when it
/// has it ({R} plus {2}), else 5 life when that leaves it above 10; None if neither can be paid.
pub fn redirect_lightning_life(g: &Game, p: PlayerId) -> Option<bool> {
    let c = g.db.id("Redirect Lightning")?;
    if can_pay_spell(g, p, c, 2, "R", false) {
        Some(false)
    } else if can_pay_spell(g, p, c, 0, "R", false)
        && g.player(p).life > 10
        && crate::engine::mana::can_pay_life(g, p, 5)
    {
        Some(true)
    } else {
        None
    }
}

/// the permanent the AI redirects a targeted spell of `kind` to: the best of the caster's own (not `m`)
pub fn redirect_to(g: &Game, actor: PlayerId, kind: &str, m: PermId) -> Option<PermId> {
    max_by(&redirect_targets(g, actor, kind, m), |x| pval(g, x))
}

/// Redirect Lightning / Untimely Malfunction / Ricochet Trap answering removal aimed at the owner's permanent `m` (the
/// response `ai::protect_response` would call, like Deflecting Swat in `mine.rs`): the best card the owner holds pays
/// its cost, and the spell is aimed at the best of the caster's own permanents instead. Redirect Lightning costs {R}
/// and {2} or 5 life, Untimely Malfunction {1}{R}, Ricochet Trap {R} after a blue spell by an opponent or {3}{R}.
/// True if the removal was redirected (and so has been applied to the new target).
pub fn redirect_removal(
    g: &mut Game,
    owner: PlayerId,
    m: PermId,
    kind: Sym,
    actor: Option<PlayerId>,
    spell: Option<CardId>,
) -> Res<bool> {
    let (Some(actor), Some(spell)) = (actor, spell) else { return Ok(false) };
    if actor == owner || matches!(&*kind, "edict" | "wipe") || (pval(g, m) < 4.0 && !g.perm(m).is_cmd) {
        return Ok(false);
    }
    let Some(t) = redirect_to(g, actor, &kind, m) else { return Ok(false) };
    for name in ["Redirect Lightning", "Untimely Malfunction", "Ricochet Trap"] {
        let castable =
            |c: &CardId| g.player(owner).hand.contains(c) && crate::engine::cast::castable(g, owner, *c, "hand");
        let Some(c) = g.db.id(name).filter(castable) else { continue };
        match name {
            "Redirect Lightning" => {
                let Some(life) = redirect_lightning_life(g, owner) else { continue };
                if life {
                    if !pay_spell(g, owner, c, 0, "R", false)? {
                        return Ok(false);
                    }
                    lose_life(g, owner, 5, Some(owner), "other", None)?;
                } else {
                    if !pay_spell(g, owner, c, 2, "R", false)? {
                        return Ok(false);
                    }
                }
            }
            "Untimely Malfunction" => {
                if !can_pay_spell(g, owner, c, 1, "R", false) {
                    continue;
                }
                if !pay_spell(g, owner, c, 1, "R", false)? {
                    return Ok(false);
                }
            }
            _ => {
                // Ricochet Trap: change the target of a spell; {R} if an opponent cast a blue spell this turn
                let (gn, pips) = if blue_spell_this_turn(g, owner) { (0, "R") } else { (3, "R") };
                if !can_pay_spell(g, owner, c, gn, pips, false) {
                    continue;
                }
                if !pay_spell(g, owner, c, gn, pips, false)? {
                    return Ok(false);
                }
            }
        }
        if !cast_from_hand(g, owner, c)? || !g.perm(t).on_bf {
            return Ok(false);
        }
        crate::glog!(g, "    {} casts {}: {} now targets {}", pname(g, owner), name, cname(g, spell), g.perm(t).name);
        apply_removal(g, Some(actor), t, &kind, Some(spell))?;
        return Ok(true);
    }
    Ok(false)
}

/// Ricochet Trap's condition: an opponent of p cast a blue spell this turn
pub fn blue_spell_this_turn(g: &Game, p: PlayerId) -> bool {
    g.opps(p).any(|q| match &g.player(q).turn_casts {
        Some((st, cs)) if *st == g.turn_stamp() => cs.iter().any(|&c| g.db.get(c).colors.has('U')),
        _ => false,
    })
}

// ================================================================== --- card-models-2: a spell or ability on the stack
const REDIRECT: &str = "Redirect Lightning";

/// q holds Redirect Lightning and can pay for it: the card
fn redirect_held(g: &Game, q: PlayerId) -> Option<CardId> {
    let c = g.db.id(REDIRECT).filter(|c| g.player(q).hand.contains(c))?;
    (crate::engine::cast::castable(g, q, c, "hand") && redirect_lightning_life(g, q).is_some()).then_some(c)
}

/// q casts Redirect Lightning (card c) at stack item `id`: the additional cost (5 life or {2}) and {R} are paid, the
/// cast is counted and the spell goes on the stack above the item, where it can be countered. True if it resolves
/// (the caller then changes the item's target); the card is in the graveyard either way.
fn cast_redirect(g: &mut Game, q: PlayerId, c: CardId, id: u32) -> Res<bool> {
    let Some(life) = redirect_lightning_life(g, q) else { return Ok(false) };
    if !crate::engine::cast::castable(g, q, c, "hand") {
        return Ok(false);
    }
    if life {
        if !pay_spell(g, q, c, 0, "R", false)? {
            return Ok(false);
        }
        lose_life(g, q, 5, Some(q), "other", None)?;
    } else {
        if !pay_spell(g, q, c, 2, "R", false)? {
            return Ok(false);
        }
    }
    remove_card(&mut g.player_mut(q).hand, c);
    let pl = g.player_mut(q);
    pl.spells_this_turn += 1;
    pl.cast_names.insert(c);
    pl.stat("spells_cast", 1);
    let name = g.stack.iter().find(|x| x.id == id).map_or(String::new(), |x| x.name.clone());
    crate::glog!(g, "    {} casts {REDIRECT} at {name}", pname(g, q));
    let cast = crate::engine::stack::cast_window(g, q, c, "hand", Ctx::default(), 6.0, vec![])?;
    if cast.is_some() {
        g.player_mut(q).gy.push(c);
    }
    g.stack_pushes += 1; // q acted: the exchange of responses goes another round (`stack::priority`)
    let there = !g.over && g.stack.iter().any(|x| x.id == id && !x.countered);
    match cast {
        Some((who, _)) if there && who != q => {
            crate::human::redirect::retarget_by(g, who, id)?; // taken: its new controller redirects
            Ok(false)
        }
        cast => Ok(cast.is_some() && there),
    }
}

/// "Change the target of target spell or ability with a single target", on an opponent's ability on the stack (item
/// `id`) aimed at q's permanent: an activated, loyalty or triggered ability of the ability language whose only target
/// is a permanent it removes (`dsl::aim`; `ctx.dsl_ab`). The AI casts Redirect Lightning when the permanent is worth
/// protecting (worth 4, or a commander) and the ability can legally be aimed at another permanent: the best one of
/// q's opponents (`dsl::retarget_ok`: its filter, hexproof and protection). True if it was cast.
pub fn redirect_ability(g: &mut Game, q: PlayerId, id: u32) -> Res<bool> {
    let Some(c) = redirect_held(g, q) else { return Ok(false) };
    if crate::engine::values::silenced(g, q) || crate::human::is_human(g, q) {
        return Ok(false);
    }
    let Some(it) = g.stack.iter().find(|x| x.id == id).cloned() else { return Ok(false) };
    let Some(t) = it.ctx.target else { return Ok(false) };
    if it.kind == StackKind::Spell || it.controller == q || it.countered || it.ctx.dsl_ab.is_none() {
        return Ok(false);
    }
    if g.perm(t).owner != q || !g.perm(t).on_bf || (pval(g, t) < 4.0 && !g.perm(t).is_cmd) {
        return Ok(false);
    }
    let cands: Vec<PermId> = g
        .opps(q)
        .flat_map(|o| g.player(o).perms.iter().chain(g.player(o).lands.iter()).copied().collect::<Vec<_>>())
        .filter(|&x| crate::dsl::retarget_ok(g, &it, x))
        .collect();
    let Some(n) = max_by(&cands, |x| pval(g, x)) else { return Ok(false) };
    if !cast_redirect(g, q, c, id)? || !g.perm(n).on_bf {
        return Ok(true);
    }
    crate::glog!(g, "    {}: {} now targets {}", REDIRECT, it.name, g.perm(n).name);
    if let Some(x) = g.stack.iter_mut().find(|x| x.id == id) {
        x.ctx.target = Some(n);
    }
    Ok(true)
}

/// Redirect Lightning on an opponent's counterspell (stack item `id`) aimed at q's important spell (importance 6 or
/// more): the counterspell is aimed at another spell on the stack it could counter, the most important one of q's
/// opponents' (never q's own). False, nothing cast, when there is no such spell.
pub fn redirect_counter(g: &mut Game, q: PlayerId, id: u32) -> Res<bool> {
    let Some(c) = redirect_held(g, q) else { return Ok(false) };
    if crate::engine::values::silenced(g, q) || crate::human::is_human(g, q) {
        return Ok(false);
    }
    let Some(it) = g.stack.iter().find(|x| x.id == id).cloned() else { return Ok(false) };
    let (Some(ctr), Some(aim)) = (it.card, it.ctx.counter) else { return Ok(false) };
    if it.kind != StackKind::Spell || it.controller == q || it.countered {
        return Ok(false);
    }
    let Some(mine) = g.stack.iter().find(|x| x.id == aim) else { return Ok(false) };
    if mine.controller != q || mine.imp < 6.0 || mine.countered {
        return Ok(false);
    }
    let alt: Vec<(u32, f64)> = g
        .stack
        .iter()
        .filter(|x| {
            x.id != id
                && x.id != aim
                && x.kind == StackKind::Spell
                && x.controller != q
                && !x.countered
                && crate::engine::stack::counter_ok_item(g, it.controller, ctr, x)
                && crate::engine::stack::counter_aim_ok(g, it.controller, ctr, x)
                && crate::engine::stack::counterable(g, x)
        })
        .map(|x| {
            // q's reading of the spell (a Tier 6 caster's Ad Nauseam is a win spell to the Tier 6 table only)
            (x.id, crate::engine::stack::value_seen_by(g, q, x).max(crate::engine::stack::imp_seen_by(g, q, x)))
        })
        .collect();
    let Some(&(n, _)) = alt.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else { return Ok(false) };
    if !cast_redirect(g, q, c, id)? {
        return Ok(true);
    }
    let to = g.stack.iter().find(|x| x.id == n).map_or(String::new(), |x| x.name.clone());
    crate::glog!(g, "    {}: {} now targets {}", REDIRECT, cname(g, ctr), to);
    if let Some(x) = g.stack.iter_mut().find(|x| x.id == id) {
        x.ctx.counter = Some(n);
    }
    Ok(true)
}

// ================================================================== Untimely Malfunction
/// Untimely Malfunction resolves. The modes: destroy target artifact; change the target of a spell or ability with a
/// single target (`redirect_removal`, the response); one or two target creatures can't block this turn. With an
/// artifact as the chosen target it is destroyed; without one, up to two of the opponents' best blockers can't block
/// (the creatures that stop the most damage: toughness then power).
fn malfunction_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    if let Some(t) = ctx.target.filter(|&t| g.perm(t).on_bf && g.perm(t).owner != p) {
        let artifact = crate::engine::values::ptypes(g, t).has(crate::cards::Types::ARTIFACT);
        if artifact {
            apply_removal(g, Some(p), t, "destroy", None)?;
            return Ok("gy");
        }
    }
    let cols = g.db.get(c).colors;
    let mut blockers: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.clone())
        .filter(|&m| crate::engine::values::may_target(g, p, cols, m) && !g.perm(m).tapped && g.is_creature(m))
        .collect();
    blockers.sort_by_key(|&m| std::cmp::Reverse(etgh(g, m) * 4 + epow(g, m)));
    let blockers = crate::engine::ward::pick_n(g, p, &blockers, 2);
    crate::engine::damage::with_targets(g, p, &blockers, |g| {
        for &m in &blockers {
            super::partials::eot_kw(g, m, "cant_block");
            crate::glog!(g, "    {} can't block this turn (Untimely Malfunction)", g.perm(m).name);
        }
        Ok(())
    })?;
    Ok("gy")
}

// ================================================================== Pyrokinesis
/// the red cards in p's hand other than `card` (Pyrokinesis exiles one instead of paying {4}{R}{R})
pub fn red_pitch(g: &Game, p: PlayerId, card: CardId) -> Vec<CardId> {
    crate::impls::vivi_spells::red_cards(g, p, card)
}

/// Pyrokinesis' alternative cost: exile a red card from p's hand (the least useful one). False if there is none.
pub fn pay_pyro_pitch(g: &mut Game, p: PlayerId, card: CardId) -> Res<bool> {
    if crate::human::is_human(g, p) {
        return crate::impls::vivi_spells::pitch_red(g, p, card);
    }
    let pitch = red_pitch(g, p, card);
    let Some(x) = crate::engine::zones::min_by(&pitch, |c| crate::engine::tutors::card_worth(g, p, c, false)) else {
        return Ok(false);
    };
    let pl = g.player_mut(p);
    remove_card(&mut pl.hand, x);
    pl.exile.push(x);
    crate::glog!(g, "    {} exiles {} (Pyrokinesis)", pname(g, p), cname(g, x));
    Ok(true)
}

/// how the AI divides Pyrokinesis' 4 damage: lethal damage to the opposing creatures worth the most (the chosen
/// target first), each only if what is left kills it and its ward can be paid with those before it; the chosen target
/// alone when its own ward cannot be (it is chosen, so the spell is countered)
pub fn pyro_split(g: &Game, p: PlayerId, first: Option<PermId>) -> Vec<(PermId, i32)> {
    let red = crate::cards::Colors::from_letters("R");
    let mut cs: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.clone())
        .filter(|&m| crate::engine::values::may_target(g, p, red, m) && g.is_creature(m) && pval(g, m) >= 0.5)
        .collect();
    cs.sort_by(|&a, &b| {
        let key = |m: PermId| (Some(m) == first, pval(g, m));
        key(b).partial_cmp(&key(a)).unwrap()
    });
    let mut left = 4;
    let mut out: Vec<(PermId, i32)> = vec![];
    for m in cs {
        let need = etgh(g, m).max(1);
        if need <= left {
            let with: Vec<PermId> = out.iter().map(|x| x.0).chain([m]).collect();
            if !crate::engine::ward::pays_all(g, p, &with) {
                if Some(m) == first {
                    return vec![(m, need)];
                }
                continue;
            }
            left -= need;
            out.push((m, need));
        }
    }
    out
}

/// Pyrokinesis: 4 damage divided among any number of target creatures
fn pyro_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    if ctx.mode == Some("split") {
        crate::impls::vivi_spells::pyro_person_split(g, p, ctx)?; // a person's targets and division
        return Ok("gy");
    }
    let split = pyro_split(g, p, ctx.target);
    let targets: Vec<PermId> = split.iter().map(|x| x.0).collect();
    crate::engine::damage::with_targets(g, p, &targets, |g| {
        for (m, n) in split {
            if g.perm(m).on_bf {
                apply_removal(g, Some(p), m, &format!("dmg{n}"), Some(c))?;
            }
        }
        Ok(())
    })?;
    Ok("gy")
}

// ================================================================== turn flags
fn set_flag(g: &mut Game, p: PlayerId, key: Sym) {
    let stamp = g.turn_stamp();
    g.player_mut(p).flag_turn.insert(key, stamp);
}

fn flag_now(g: &Game, p: PlayerId, key: Sym) -> bool {
    g.player(p).flag_turn.get(key) == Some(&g.turn_stamp())
}

// ================================================================== Scout's Warning
/// p's next creature card this turn can be played as though it had flash (set by Scout's Warning; the engine's
/// "can this card be cast now" check reads it, and calls `scout_flash_used` when a creature card is cast with it)
pub fn scout_flash_active(g: &Game, p: PlayerId) -> bool {
    flag_now(g, p, "scout_flash")
}

/// a creature card was played: the Warning's grant is spent
pub fn scout_flash_used(g: &mut Game, p: PlayerId) {
    g.player_mut(p).flag_turn.shift_remove("scout_flash");
}

/// Scout's Warning: the next creature card you play this turn can be played as though it had flash; draw a card
fn scout_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    set_flag(g, p, "scout_flash");
    crate::engine::zones::draw(g, p, 1, false)?;
    Ok("gy")
}

// ================================================================== Kozilek's Command
/// the opposing creature Kozilek's Command (or any exile-by-mana-value effect) would exile for X: the best one whose
/// mana value is X or less (a token has mana value 0) and whose ward it can pay
fn exile_target_for(g: &Game, p: PlayerId, c: CardId, x: i32) -> Option<PermId> {
    let cols = g.db.get(c).colors;
    let mut cs: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.clone())
        .filter(|&m| {
            crate::engine::values::may_target(g, p, cols, m)
                && g.is_creature(m)
                && crate::engine::values::mv_of(g, m) as i32 <= x
        })
        .collect();
    cs.sort_by(|&a, &b| pval(g, b).total_cmp(&pval(g, a)));
    crate::engine::ward::pick_n(g, p, &cs, 1).first().copied()
}

/// the cards Kozilek's Command's graveyard mode would exile: up to X from the opponents' graveyards, creatures (the
/// reanimation targets) with the highest mana value first
fn gy_exile_picks(g: &Game, p: PlayerId, x: i32) -> Vec<(PlayerId, CardId)> {
    let mut all: Vec<(PlayerId, CardId)> =
        g.opps(p).flat_map(|q| g.player(q).gy.iter().map(move |&c| (q, c)).collect::<Vec<_>>()).collect();
    all.retain(|&(_, c)| g.db.get(c).creature);
    all.sort_by_key(|&(_, c)| std::cmp::Reverse(g.db.get(c).cmc));
    all.truncate(x.max(0) as usize);
    all
}

// The modes of the two commands, by their printed order. A spell carries what was chosen as it was cast (CR 601.2b-c):
// `Ctx::modes`, `Ctx::slots` (one entry a mode, empty for a mode with no permanent or player target) and `Ctx::cards`
// (Kozilek's graveyard cards)
pub(crate) const KOZILEK: &str = "Kozilek's Command";
pub(crate) const CONFLUENCE: &str = "Eldrazi Confluence";
pub(crate) const SPAWN: usize = 0;
pub(crate) const SCRY: usize = 1;
pub(crate) const EXILE: usize = 2;
pub(crate) const GRAVES: usize = 3;
pub(crate) const SHRINK: usize = 0;
pub(crate) const FLICKER: usize = 1;
pub(crate) const SCION: usize = 2;

pub(crate) type Pick = (Option<PermId>, Option<PlayerId>);

/// what mode `mode` of p's command c may target now (`x`: the X chosen). Empty for a mode that targets no permanent
/// or player, and for a card that is neither
pub(crate) fn command_targets(g: &Game, p: PlayerId, c: CardId, mode: usize, x: i32) -> Vec<Target> {
    let cols = g.db.get(c).colors;
    let perms = |ok: &dyn Fn(PermId) -> bool| {
        g.players
            .iter()
            .filter(|q| q.alive)
            .flat_map(|q| q.perms.iter().chain(q.lands.iter().filter(|l| !q.perms.contains(l))).copied())
            .filter(|&m| {
                g.perm(m).on_bf && !g.perm(m).phased && ok(m) && crate::engine::values::may_target(g, p, cols, m)
            })
            .map(Target::Perm)
            .collect::<Vec<_>>()
    };
    let players = || {
        g.players
            .iter()
            .filter(|q| crate::engine::values::may_target_player(g, p, q.id, cols))
            .map(|q| Target::Player(q.id))
            .collect::<Vec<_>>()
    };
    let creature = |m: PermId| g.is_creature(m);
    match (&*g.db.get(c).name, mode) {
        (KOZILEK, SPAWN | SCRY) => players(),
        (KOZILEK, EXILE) => perms(&|m| creature(m) && crate::engine::values::mv_of(g, m) as i32 <= x),
        (CONFLUENCE, SHRINK) => perms(&creature),
        (CONFLUENCE, FLICKER) => perms(&|m| !has_type(g, m, crate::cards::Types::LAND)),
        _ => vec![],
    }
}

/// record the modes and their targets on the cast
pub(crate) fn set_command(ctx: &mut Ctx, picks: Vec<(usize, Pick)>) {
    ctx.modes = Some(picks.iter().map(|x| x.0).collect());
    crate::engine::cast::set_targets(ctx, picks.into_iter().map(|x| x.1).collect());
}

/// the AI's modes and targets for the command it is casting (nothing for another card)
pub(crate) fn ai_command(g: &Game, p: PlayerId, c: CardId, ctx: &mut Ctx) {
    match &*g.db.get(c).name {
        KOZILEK => ai_kozilek(g, p, c, ctx),
        CONFLUENCE => ai_confluence(g, p, c, ctx),
        _ => {}
    }
}

/// Kozilek's Command ({X}{C}{C}, choose two): the AI scores the four modes and takes the best two. Exile a creature
/// with mana value X or less: the creature's value; scry X then draw: 2; X Eldrazi Spawn: 0.4 per Spawn (up to 5);
/// exile up to X cards from graveyards: 1.5 when an opponent has a creature card there.
fn ai_kozilek(g: &Game, p: PlayerId, c: CardId, ctx: &mut Ctx) {
    let x = ctx.x.max(0);
    // the creature it was aimed at as it was cast, else the best X reaches
    let target = ctx
        .target
        .filter(|&m| g.perm(m).on_bf && g.is_creature(m) && crate::engine::removal::x_allows(g, c, x, m))
        .or_else(|| exile_target_for(g, p, c, x));
    let picks = gy_exile_picks(g, p, x);
    let mut modes: Vec<(f64, usize)> =
        vec![(2.0 + 0.01, SCRY), (0.4 * x.min(5) as f64, SPAWN), (if picks.is_empty() { 0.0 } else { 1.5 }, GRAVES)];
    if let Some(m) = target {
        modes.push((pval(g, m).max(2.5), EXILE)); // (a mode with no legal target can't be chosen)
    }
    modes.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap());
    let mut chosen: Vec<usize> = modes.iter().take(2).map(|m| m.1).collect();
    chosen.sort_unstable();
    ctx.cards = if chosen.contains(&GRAVES) { picks.into_iter().map(|x| x.1).collect() } else { vec![] };
    let targets = chosen.iter().map(|&m| match m {
        EXILE => (m, (target, None)),
        SPAWN | SCRY => (m, (None, Some(p))),
        _ => (m, (None, None)),
    });
    set_command(ctx, targets.collect());
}

/// is the target a mode was given still one it may have
fn command_legal(g: &Game, p: PlayerId, c: CardId, mode: usize, x: i32, t: Pick) -> bool {
    let all = command_targets(g, p, c, mode, x);
    t.0.is_some_and(|m| all.contains(&Target::Perm(m))) || t.1.is_some_and(|q| all.contains(&Target::Player(q)))
}

/// each mode chosen with its target, legal ones only. None: it had targets and none is legal any more (CR 608.2b)
fn command_picks(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Option<Vec<(usize, Pick)>> {
    let picks: Vec<(usize, Pick)> = ctx.modes.iter().flatten().copied().zip(ctx.slots.iter().copied()).collect();
    let targeted = picks.iter().any(|x| x.1.0.is_some() || x.1.1.is_some()) || !ctx.cards.is_empty();
    let held = |card: &CardId| g.players.iter().any(|q| q.gy.contains(card));
    let legal: Vec<(usize, Pick)> = picks
        .into_iter()
        .map(|(mode, t)| {
            let ok = command_legal(g, p, c, mode, ctx.x, t);
            (mode, if ok { t } else { (None, None) })
        })
        .collect();
    let any = legal.iter().any(|x| x.1.0.is_some() || x.1.1.is_some()) || ctx.cards.iter().any(held);
    (!targeted || any).then_some(legal)
}

fn kozilek_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let mut ctx = ctx.clone();
    if ctx.modes.is_none() {
        ai_kozilek(g, p, c, &mut ctx);
    }
    let x = ctx.x.max(0);
    let Some(picks) = command_picks(g, p, c, &ctx) else {
        crate::glog!(g, "    Kozilek's Command fizzles (its targets are gone or no longer legal)");
        return Ok("gy");
    };
    // carried out in the printed order (CR 608.2c: the mode numbers are in it); an unpaid ward on the creature counters
    // the whole spell (CR 702.21a)
    let warded: Vec<PermId> = picks.iter().filter(|x| x.0 == EXILE).filter_map(|x| x.1.0).collect();
    crate::engine::damage::with_targets(g, p, &warded, |g| {
        for &(mode, t) in &picks {
            match (mode, t) {
                (EXILE, (Some(m), _)) => apply_removal(g, Some(p), m, "exile", Some(c))?,
                (SCRY, (_, Some(q))) => {
                    crate::cardcode::scry(g, q, x, false)?;
                    crate::engine::zones::draw(g, q, 1, false)?;
                }
                (SPAWN, (_, Some(q))) if x > 0 => {
                    let spec = crate::engine::zones::Tokens {
                        tgh: Some(1),
                        color: Some(crate::cards::Colors::NONE),
                        types: vec!["eldrazi", "spawn"],
                        ..crate::engine::zones::Tokens::new(x as u32, 0)
                    };
                    crate::engine::zones::make_tokens(g, q, spec)?;
                }
                (GRAVES, _) => {
                    let mut n = 0;
                    for &card in &ctx.cards {
                        if let Some(pl) = g.players.iter_mut().find(|q| q.gy.contains(&card)) {
                            remove_card(&mut pl.gy, card);
                            pl.exile.push(card);
                            n += 1;
                        }
                    }
                    crate::glog!(g, "    {} exiles {n} cards from graveyards (Kozilek's Command)", pname(g, p));
                }
                _ => {}
            }
        }
        Ok(())
    })?;
    Ok("gy")
}

// ================================================================== Eldrazi Confluence
/// Eldrazi Confluence ({2}{C}{C}, choose three, the same mode may be chosen more than once): the AI spends its three
/// choices like this. +3/-3 on the opposing creatures worth the most per choice (a creature of toughness 4 to 6 takes
/// two choices, 7 to 9 three), each only if the choices left can kill it; then each remaining choice exiles and returns
/// (tapped) a different permanent of its own with an enters effect worth at least 3 (`t2::blink_value`), else it makes
/// a 1/1 Eldrazi Scion.
fn ai_confluence(g: &Game, p: PlayerId, c: CardId, ctx: &mut Ctx) {
    let mut left = 3;
    let cols = g.db.get(c).colors;
    let mut cs: Vec<(PermId, i32, f64)> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.clone())
        .filter(|&m| crate::engine::values::may_target(g, p, cols, m) && g.is_creature(m))
        .map(|m| (m, (etgh(g, m).max(1) + 2) / 3, pval(g, m)))
        .collect();
    cs.sort_by(|a, b| (b.2 / b.1 as f64).partial_cmp(&(a.2 / a.1 as f64)).unwrap());
    let mut picks: Vec<(usize, Pick)> = vec![];
    let mut targets: Vec<PermId> = vec![];
    for (m, k, v) in cs {
        if k <= left && v >= 0.5 {
            targets.push(m);
            if !crate::engine::ward::pays_all(g, p, &targets) {
                targets.pop(); // its ward is beyond what is left: the choice goes elsewhere
                continue;
            }
            left -= k;
            picks.extend((0..k).map(|_| (SHRINK, (Some(m), None))));
        }
    }
    // the rest: blink our best enters-effect permanents, else Scions
    let mut own: Vec<(PermId, i32)> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.perm(m).on_bf && !g.perm(m).phased && !g.perm(m).token && !untargetable(g, m))
        .map(|m| (m, crate::impls::t2::blink_value(g, p, m)))
        .filter(|&(m, v)| v >= 3 && g.perm(m).cd.is_some_and(|c| !g.db.get(c).land))
        .collect();
    own.sort_by_key(|&(_, v)| std::cmp::Reverse(v));
    for i in 0..left as usize {
        picks.push(match own.get(i) {
            Some(&(m, _)) => (FLICKER, (Some(m), None)),
            None => (SCION, (None, None)),
        });
    }
    picks.sort_by_key(|x| x.0);
    set_command(ctx, picks);
}

fn confluence_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let mut ctx = ctx.clone();
    if ctx.modes.is_none() {
        ai_confluence(g, p, c, &mut ctx);
    }
    let Some(picks) = command_picks(g, p, c, &ctx) else {
        crate::glog!(g, "    Eldrazi Confluence fizzles (its targets are gone or no longer legal)");
        return Ok("gy");
    };
    let mut warded: Vec<PermId> = picks.iter().filter_map(|x| x.1.0).collect();
    warded.sort_by_key(|m| m.0);
    warded.dedup();
    crate::engine::damage::with_targets(g, p, &warded, |g| {
        let shrunk: Vec<PermId> = picks.iter().filter(|x| x.0 == SHRINK).filter_map(|x| x.1.0).collect();
        for (i, &m) in shrunk.iter().enumerate() {
            super::common::eot(g, m, 3, -3);
            if !shrunk[i + 1..].contains(&m) {
                let k = shrunk.iter().filter(|&&x| x == m).count();
                crate::glog!(g, "    {} gets +{}/-{} (Eldrazi Confluence)", g.perm(m).name, 3 * k, 3 * k);
            }
        }
        for &(mode, (t, _)) in &picks {
            match (mode, t) {
                (FLICKER, Some(m)) if g.perm(m).on_bf => {
                    if let Some(n) = crate::impls::t2::blink(g, p, m)? {
                        g.perm_mut(n).tapped = true; // "return it to the battlefield tapped"
                    }
                }
                (SCION, _) => {
                    let spec = crate::engine::zones::Tokens {
                        tgh: Some(1),
                        color: Some(crate::cards::Colors::NONE),
                        types: vec!["eldrazi", "scion"],
                        ..crate::engine::zones::Tokens::new(1, 1)
                    };
                    crate::engine::zones::make_tokens(g, p, spec)?;
                }
                _ => {}
            }
        }
        Ok(())
    })?;
    Ok("gy")
}

// ================================================================== removal with a price
/// the best opposing permanent of one of these types (creature, enchantment, planeswalker ...) p may target
fn best_opposing(g: &Game, p: PlayerId, ok: impl Fn(&Game, PermId) -> bool) -> Option<PermId> {
    let cs: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.clone())
        .filter(|&m| g.perm(m).on_bf && !g.perm(m).phased && !untargetable(g, m) && ok(g, m))
        .collect();
    max_by(&cs, |m| pval(g, m))
}

fn has_type(g: &Game, m: PermId, t: crate::cards::Types) -> bool {
    crate::engine::values::ptypes(g, m).has(t)
}

// ================================================================== Get Lost
/// Get Lost: destroy target creature, enchantment, or planeswalker. The engine aims it at a creature (its `tgt=c`
/// tag); with none chosen it takes the best opposing enchantment or planeswalker. (The two Map tokens its controller
/// creates are not modeled: the engine has no noncreature artifact tokens or explore-on-Map.)
fn get_lost_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    use crate::cards::Types;
    let t = match ctx.target {
        Some(t) => Some(t).filter(|&t| g.perm(t).on_bf),
        None => best_opposing(g, p, |g, m| has_type(g, m, Types::ENCHANTMENT) || has_type(g, m, Types::PLANESWALKER)),
    };
    if let Some(t) = t {
        apply_removal(g, Some(p), t, "destroy", Some(c))?;
    }
    Ok("gy")
}

// ================================================================== Erode
/// Erode: destroy target creature or planeswalker; its controller may search for a basic land, put it onto the
/// battlefield tapped, then shuffle (the AI always searches)
fn erode_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let Some(t) = ctx.target.filter(|&t| g.perm(t).on_bf) else { return Ok("gy") };
    let owner = g.perm(t).owner;
    apply_removal(g, Some(p), t, "destroy", Some(c))?;
    crate::engine::zones::land_ramp(g, owner, 1, true)?; // one search, one shuffle
    Ok("gy")
}

// ================================================================== Soul Partition
/// Soul Partition: exile target nonland permanent; for as long as that card remains exiled its owner may play it, and
/// a spell an opponent of the caster casts that way costs {2} more. Modeled as exile, then the owner's card returns to
/// the owner's hand (a token is gone for good): the owner replays it at normal cost, since the engine has no
/// "play from exile" zone or cost tax (engine need).
fn soul_partition_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let Some(t) = ctx.target.filter(|&t| g.perm(t).on_bf) else { return Ok("gy") };
    let (owner, card, token) = (g.perm(t).owner, g.perm(t).cd, g.perm(t).token);
    apply_removal(g, Some(p), t, "exile", Some(c))?;
    if let Some(card) = card.filter(|_| !token && !g.perm(t).on_bf)
        && g.player(owner).exile.contains(&card)
    {
        let pl = g.player_mut(owner);
        pl.exile.take(card);
        pl.hand.push(card);
        crate::glog!(g, "    {} may play {} again (Soul Partition)", pname(g, owner), cname(g, card));
    }
    Ok("gy")
}

// ================================================================== Calamity's Wake
/// Calamity's Wake: exile all graveyards; players can't cast noncreature spells this turn; exile Calamity's Wake
fn calamity_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let mut n = 0;
    for i in 0..g.players.len() {
        let pl = &mut g.players[i];
        n += pl.gy.len();
        let gy = std::mem::take(&mut pl.gy);
        pl.exile.extend(gy);
    }
    crate::glog!(g, "    {} exiles {} cards from all graveyards (Calamity's Wake)", pname(g, p), n);
    for a in g.players.iter().filter(|x| x.alive).map(|x| x.id).collect::<Vec<_>>() {
        crate::engine::cast::lock_this_turn(g, a, crate::state::LockKind::Noncreature); // players can't cast noncreature spells
    }
    Ok("exile")
}

// ================================================================== Emerald Charm
fn non_aura_enchantment(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| {
        let d = g.db.get(c);
        d.types.has(crate::cards::Types::ENCHANTMENT) && !d.has_subtype("aura")
    })
}

/// Emerald Charm (choose one): destroy target non-Aura enchantment (the best opposing one, the chosen target first),
/// else untap target permanent (one of the caster's own: a land, else its best tapped permanent). The third mode, a
/// creature loses flying until end of turn, is not chosen (engine need: no way to remove a keyword for a turn).
fn emerald_charm_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let ench = match ctx.target {
        Some(t) => Some(t).filter(|&t| g.perm(t).on_bf && non_aura_enchantment(g, t)),
        None => best_opposing(g, p, non_aura_enchantment),
    };
    if let Some(t) = ench {
        apply_removal(g, Some(p), t, "destroy", Some(c))?;
    }
    if ench.is_some() || ctx.target.is_some() {
        return Ok("gy");
    }
    if let Some(l) = g.player(p).lands.iter().copied().find(|&l| g.perm(l).tapped) {
        g.perm_mut(l).tapped = false;
        crate::glog!(g, "    {} untaps a land (Emerald Charm)", pname(g, p));
        return Ok("gy");
    }
    let tapped: Vec<PermId> =
        g.player(p).perms.iter().copied().filter(|&m| g.perm(m).on_bf && g.perm(m).tapped).collect();
    if let Some(m) = max_by(&tapped, |m| pval(g, m)) {
        g.perm_mut(m).tapped = false;
        crate::glog!(g, "    {} untaps {} (Emerald Charm)", pname(g, p), g.perm(m).name);
    }
    Ok("gy")
}

// ================================================================== Sunscour
/// the white cards in p's hand other than `card` (Sunscour exiles two instead of paying {5}{W}{W})
pub fn white_pitch(g: &Game, p: PlayerId, card: CardId) -> Vec<CardId> {
    g.player(p).hand.iter().copied().filter(|&x| x != card && g.db.get(x).colors.has('W')).collect()
}

/// Sunscour's alternative cost: exile two white cards from p's hand (the two least useful). False, nothing paid, if p
/// has fewer than two. The destroy-all-creatures effect is the card's `wipe=destroy` tag.
pub fn pay_sunscour_pitch(g: &mut Game, p: PlayerId, card: CardId) -> Res<bool> {
    let mut pitch = white_pitch(g, p, card);
    if pitch.len() < 2 {
        return Ok(false);
    }
    for _ in 0..2 {
        let x = crate::engine::zones::min_by(&pitch, |c| crate::engine::tutors::card_worth(g, p, c, false)).unwrap();
        remove_card(&mut pitch, x);
        let pl = g.player_mut(p);
        remove_card(&mut pl.hand, x);
        pl.exile.push(x);
        crate::glog!(g, "    {} exiles {} (Sunscour)", pname(g, p), cname(g, x));
    }
    Ok(true)
}

// ================================================================== Gleaming Splendor
/// Gleaming Splendor: whenever an opponent draws their second card each turn, you create a Treasure
fn splendor_draw(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src); // whoever controlled it as it triggered (CR 603.3a)
    // the queued trigger resolves even if the enchantment left (CR 113.7a): no source-live guard
    if p != o
        && g.draw_ord == 2 // the ordinal as the card was drawn, not `draw_n` read when held triggers flush
        && g.player(o).alive
        && crate::engine::stack::trigger_window(g, o, Some(src), "create a Treasure", None)?
    {
        crate::glog!(
            g,
            "    {} draws a second card: {} creates a Treasure (Gleaming Splendor)",
            pname(g, p),
            pname(g, o)
        );
        crate::engine::zones::add_treasure(g, o, 1)?;
    }
    Ok(())
}

/// {2}{W}: two target players each draw a card. The AI uses it in the end step of an opponent's turn, once that
/// opponent has drawn exactly one card (their card from this ability is then their second: a Treasure), when it has
/// the mana to spare.
pub fn splendor_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some() || crate::human::is_human(g, p) || g.perm(src).owner != p || !g.perm(src).on_bf {
        return Ok(vec![]);
    }
    let Some(q) = g.active.filter(|&q| q != p && g.player(q).alive) else { return Ok(vec![]) };
    if g.player(q).draw_st != Some(g.turn_stamp()) || g.player(q).draw_n != 1 || !can_pay(g, p, 2, "W", false) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 2.2,
        label: "Gleaming Splendor: two players draw".into(),
        act: Some(crate::hooks::Action::Ability { src, f: splendor_go, arg: q.0 as i64 }),
    }])
}

fn splendor_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let q = PlayerId(arg as u8);
    if !g.perm(src).on_bf || !g.player(q).alive || !can_pay(g, p, 2, "W", false) {
        return Ok(false);
    }
    if !pay(g, p, 2, "W", false)? {
        return Ok(false);
    }
    if !crate::engine::stack::ability_window(g, p, Some(src), "two target players each draw a card", Some(3.0), None)? {
        return Ok(true);
    }
    crate::engine::zones::draw(g, p, 1, false)?;
    crate::engine::zones::draw(g, q, 1, false)?;
    Ok(true)
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    register_alt_costs(r, db)?;
    r.card(db, "Untimely Malfunction")?.resolve = Some(malfunction_resolve);
    r.card(db, "Pyrokinesis")?.resolve = Some(pyro_resolve);
    r.card(db, "Scout's Warning")?.resolve = Some(scout_resolve);
    r.card(db, "Kozilek's Command")?.resolve = Some(kozilek_resolve);
    r.card(db, "Eldrazi Confluence")?.resolve = Some(confluence_resolve);
    r.card(db, "Get Lost")?.resolve = Some(get_lost_resolve);
    r.card(db, "Erode")?.resolve = Some(erode_resolve);
    r.card(db, "Soul Partition")?.resolve = Some(soul_partition_resolve);
    r.card(db, "Calamity's Wake")?.resolve = Some(calamity_resolve);
    r.card(db, "Emerald Charm")?.resolve = Some(emerald_charm_resolve);
    let c = r.card(db, "Gleaming Splendor")?;
    c.draw = Some(splendor_draw);
    c.options = Some(splendor_options);
    Ok(())
}

// ================================================================== alternative costs (engine/altcost.rs)
fn pyro_alt_ok(g: &Game, p: PlayerId, card: CardId, _spell: Option<CardId>) -> bool {
    !red_pitch(g, p, card).is_empty()
}

fn pyro_alt_pay(g: &mut Game, p: PlayerId, card: CardId, _spell: Option<CardId>) -> Res<bool> {
    pay_pyro_pitch(g, p, card)
}

fn sunscour_alt_ok(g: &Game, p: PlayerId, card: CardId, _spell: Option<CardId>) -> bool {
    white_pitch(g, p, card).len() >= 2
}

fn sunscour_alt_pay(g: &mut Game, p: PlayerId, card: CardId, _spell: Option<CardId>) -> Res<bool> {
    pay_sunscour_pitch(g, p, card)
}

/// Pyrokinesis gives up one card, Sunscour two
fn pitch_lost(g: &Game, _p: PlayerId, card: CardId, _spell: Option<CardId>) -> f64 {
    if &*g.db.get(card).name == "Sunscour" { 2.0 } else { 1.0 }
}

/// the alternative-cost slots of Pyrokinesis and Sunscour (set in `register`)
pub fn register_alt_costs(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, "Pyrokinesis")?.alt_cost =
        Some(crate::hooks::AltCost { mana: None, ok: pyro_alt_ok, pay: pyro_alt_pay, lost: pitch_lost });
    r.card(db, "Sunscour")?.alt_cost =
        Some(crate::hooks::AltCost { mana: None, ok: sunscour_alt_ok, pay: sunscour_alt_pay, lost: pitch_lost });
    Ok(())
}
