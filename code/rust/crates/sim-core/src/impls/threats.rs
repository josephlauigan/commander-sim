//! Sauron's speed and backup-win cards (brief: rust/agents/archive/sauron-threats.md). The cards are in no decklist;
//! the lead
//! tests them with `--swap`, so every AI decision here is gated on the Sauron seat (`key == "sauron"`) or works for
//! any deck holding the card.
//!
//! - **Grishnákh, Brash Instigator**: amass Orcs 2, then (a reflexive trigger) gain control of the best nonlegendary
//!   creature an opponent controls with power at most the Army's, until end of turn: untapped, hasty (`marchesa::steal`
//!   returns it at the end step).
//! - **Dreadhorde Invasion**: the compiled upkeep (lose 1, amass Zombies 1) plus the lifelink clause: a Zombie token with
//!   power 6 or more gains lifelink as it attacks. The Army is a Zombie (amass Zombies makes it one), so with Invasion out
//!   every Army counts; the one gap is the turn before Invasion's first upkeep, when an Orc Army that never amassed
//!   Zombies is not one yet.
//! - **Lazotep Reaver** (amass Zombies 1 on entering) and **Grim Initiate** (first strike; dies: amass Zombies 1) are
//!   compiled abilities; `Zones::amass` puts the counters on the Army you control whatever its type (701.47a).
//! - **Torment of Hailfire** ({X}{B}{B}): X times, each opponent loses 3 life unless they sacrifice a nonland permanent or
//!   discard a card. Each opponent takes the cheapest way out each time (`torment_pick`): the least valuable card or
//!   permanent, or the 3 life while their life total makes that the lesser loss. The AI casts it when it kills, or late.
//! - **Dualcaster Mage** (flash; enters: copy target instant or sorcery spell) is flashed in over a worthwhile spell
//!   (an X drain or Torment of Hailfire at X >= 3, burn, draw; the copy keeps X). There is no combo detection (JD: no
//!   infinite combos in Sauron); with no spell worth copying it is a plain 2/2 the AI casts late.
//! - **Exsanguinate** is yshtola.rs's X drain (its option ran for the Sauron seat until 2026-11-01); Talisman of
//!   Indulgence, Rakdos Signet and Fellwar Stone are modeled elsewhere (mine.rs, the rock tags, mana.rs).

use crate::cards::CardDb;
use crate::engine::cast::{cast_card, copy_spell};
use crate::engine::life::lose_life;
use crate::engine::mana::{can_pay_spell, pay_spell, total_mana_spell};
use crate::engine::removal::apply_removal;
use crate::engine::repl;
use crate::engine::stack::trigger_window;
use crate::engine::tutors::card_worth;
use crate::engine::values::{army_of, epow, etgh, pval, untargetable};
use crate::engine::zones::{amass, die, discard_cards, max_by};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game};
use crate::sym::{Sym, intern};

pub const GRISHNAKH: &str = "Grishnákh, Brash Instigator";
pub const INVASION: &str = "Dreadhorde Invasion";
pub const TORMENT: &str = "Torment of Hailfire";
pub const DUALCASTER: &str = "Dualcaster Mage";

// ================================================================== Grishnákh, Brash Instigator
/// the creature Grishnákh's trigger takes: the most valuable nonlegendary opposing creature with power at most
/// `max_pow` (the amassed Army's power)
pub fn grishnakh_victim(g: &Game, p: PlayerId, max_pow: i32) -> Option<PermId> {
    let cands: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| {
            g.is_creature(m)
                && !g.perm(m).phased
                && !untargetable(g, m)
                && !crate::impls::mine::is_legendary(g, m)
                && epow(g, m) <= max_pow
        })
        .collect();
    max_by(&cands, |m| pval(g, m))
}

fn grishnakh_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    if !trigger_window(g, o, Some(src), "amass Orcs 2", None)? {
        return Ok(());
    }
    amass(g, o, 2)?;
    let Some(a) = army_of(g, o) else { return Ok(()) };
    let Some(t) = grishnakh_victim(g, o, epow(g, a)) else { return Ok(()) };
    let name = format!("gain control of {} until end of turn", g.perm(t).name);
    if trigger_window(g, o, Some(src), &name, None)? && g.perm(t).on_bf && !g.perm(t).phased {
        crate::impls::marchesa::steal(g, o, t, true)?;
    }
    Ok(())
}

// ================================================================== Dreadhorde Invasion
fn is_zombie_token(g: &Game, p: PlayerId, m: PermId) -> bool {
    let x = g.perm(m);
    x.token && x.owner == p && (x.army || crate::engine::values::has_type(g, m, "zombie"))
}

/// whenever a Zombie token you control with power 6 or greater attacks, it gains lifelink until end of turn
fn invasion_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if g.perm(src).owner != p || g.perm(src).phased {
        return Ok(vec![]);
    }
    let life = intern("lifelink");
    for &m in atk {
        if !is_zombie_token(g, p, m) || epow(g, m) < 6 || g.perm(m).eot_kw.contains(&life) {
            continue;
        }
        if trigger_window(g, p, Some(src), &format!("{} gains lifelink", g.perm(m).name), None)? {
            g.perm_mut(m).eot_kw.push(life);
        }
    }
    Ok(vec![])
}

// ================================================================== Torment of Hailfire
/// what an opponent gives up to Torment of Hailfire's process: the card/permanent and its worth, or the 3 life
#[derive(Clone, Copy, Debug, PartialEq)]
enum Give {
    Card(CardId),
    Perm(PermId),
    Life,
}

/// how much 3 life is worth to a player at this life total (a card is worth `card_worth / 10`, a permanent `pval`)
fn life_cost(life: i32) -> f64 {
    if life <= 3 { f64::INFINITY } else { 3.0 * (25.0 / life as f64) }
}

/// the cheapest way out for q: (the item, its worth), None when nothing is left to give
fn cheapest(g: &Game, q: PlayerId, skip_c: &[CardId], skip_m: &[PermId]) -> Option<(Give, f64)> {
    let pl = g.player(q);
    let mut best: Option<(Give, f64)> = None;
    for &c in &pl.hand {
        if skip_c.contains(&c) {
            continue;
        }
        let w0 = card_worth(g, q, c, false) / 10.0;
        let w = w0 + crate::ai::table_fixes::steal_cost_card(g, q, c, w0); // --- ai-table-fixes: AI_SACSTEAL
        if best.is_none_or(|b| w < b.1) {
            best = Some((Give::Card(c), w));
        }
    }
    for &m in &pl.perms {
        if skip_m.contains(&m) || g.perm(m).phased {
            continue;
        }
        let w = pval(g, m) + if g.perm(m).is_cmd { 6.0 } else { 0.0 } + crate::ai::table_fixes::steal_cost(g, q, m); // --- ai-table-fixes: AI_SACSTEAL
        if best.is_none_or(|b| w < b.1) {
            best = Some((Give::Perm(m), w));
        }
    }
    best
}

/// one iteration of the process for q at `life` with the given items already given up: what q does
fn torment_pick(g: &Game, q: PlayerId, life: i32, skip_c: &[CardId], skip_m: &[PermId]) -> (Give, f64) {
    match cheapest(g, q, skip_c, skip_m) {
        Some((item, w)) if w < life_cost(life) || life <= 3 => (item, w),
        _ => (Give::Life, life_cost(life).min(30.0)),
    }
}

/// the whole process for q, played on paper: (life lost, the worth of what was given up)
fn torment_sim(g: &Game, q: PlayerId, x: i32) -> (i32, f64) {
    let (mut life, mut lost, mut worth) = (g.player(q).life, 0, 0.0);
    let (mut sc, mut sm): (Vec<CardId>, Vec<PermId>) = (vec![], vec![]);
    for _ in 0..x {
        if life <= 0 {
            break;
        }
        match torment_pick(g, q, life, &sc, &sm) {
            (Give::Card(c), w) => {
                sc.push(c);
                worth += w;
            }
            (Give::Perm(m), w) => {
                sm.push(m);
                worth += w;
            }
            (Give::Life, _) => {
                life -= 3;
                lost += 3;
            }
        }
    }
    (lost, worth)
}

/// the person's turn in the process: lose 3 life, sacrifice a nonland permanent, or discard a card
fn torment_human(g: &mut Game, p: PlayerId, q: PlayerId, i: i32, x: i32) -> Res {
    let perms: Vec<PermId> = g
        .player(q)
        .perms
        .iter()
        .copied()
        .filter(|&m| !g.perm(m).phased && g.perm(m).cd.is_some_and(|c| !g.db.get(c).land))
        .collect();
    let mut labels = vec!["lose 3 life".to_string()];
    let mut kinds = vec![0];
    if !perms.is_empty() {
        labels.push("sacrifice a nonland permanent".into());
        kinds.push(1);
    }
    if !g.player(q).hand.is_empty() {
        labels.push("discard a card".into());
        kinds.push(2);
    }
    let k = crate::human::choices::choose_one(
        g,
        q,
        "choose",
        &format!(
            "Torment of Hailfire: lose 3 life unless you sacrifice a nonland permanent or discard a card ({i} of {x})"
        ),
        &labels,
    )?;
    match kinds[k] {
        1 => crate::human::choices::sacrifice_permanent(
            g,
            q,
            &perms,
            "Torment of Hailfire: sacrifice a nonland permanent",
        ),
        2 => crate::human::choices::discard(g, q, 1, "Torment of Hailfire: discard a card"),
        _ => lose_life(g, q, 3, Some(p), "drain", None),
    }
}

/// {X}{B}{B}: repeat X times: each opponent loses 3 life unless they sacrifice a nonland permanent or discard a card
fn torment_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let x = ctx.x.max(0);
    crate::glog!(g, "    Torment of Hailfire (X = {x})");
    for i in 0..x {
        for q in g.opps(p).collect::<Vec<_>>() {
            if !g.player(q).alive || g.over {
                continue;
            }
            if crate::human::is_human(g, q) {
                torment_human(g, p, q, i + 1, x)?;
                continue;
            }
            let life = g.player(q).life;
            match torment_pick(g, q, life, &[], &[]) {
                (Give::Card(c), _) => {
                    crate::glog!(g, "      {} discards {}", g.player(q).name, g.db.get(c).name);
                    discard_cards(g, q, &[c])?;
                }
                (Give::Perm(m), _) => {
                    crate::glog!(g, "      {} sacrifices {}", g.player(q).name, g.perm(m).name);
                    die(g, m, "sac")?;
                }
                (Give::Life, _) => {
                    lose_life(g, q, 3, Some(p), "drain", None)?;
                }
            }
        }
        crate::engine::life::check_state(g)?;
        if g.over {
            break;
        }
    }
    Ok("gy")
}

fn late(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).turns >= 8 || total_mana_spell(g, p, c, false) >= 9
}

/// the AI's X for Torment of Hailfire: all the mana it has
fn torment_x(g: &Game, p: PlayerId, c: CardId) -> Option<i32> {
    let x = crate::ai::brain::max_x(g, p, c, 1, false); // `cost_of_x`: a reducer applies to the generic part with X
    (x >= 1).then_some(x)
}

/// Torment of Hailfire as a Sauron main-phase play: a finisher (it kills an opponent) or a late-game strip of
/// every opponent's cards and permanents
fn torment_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || g.active != Some(p) || !g.player(p).hand.contains(&c) {
        return Ok(vec![]);
    }
    Ok(torment_option(g, c, p, torment_go).into_iter().collect())
}

/// --- gycast: Torment of Hailfire cast from the graveyard under a permission (`gycast::gyp`): the hand option's twin, scored
/// less the 0.5 of an exiled recast
pub fn torment_gy_option(g: &Game, p: PlayerId, c: CardId) -> Option<Opt> {
    crate::engine::gycast::gyp(g, p, c)?;
    let mut o = torment_option(g, c, p, torment_gy_go)?;
    o.utility -= crate::engine::gycast::EXILED_PEN;
    o.label.push_str(" (graveyard)");
    Some(o)
}

fn torment_gy_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    crate::engine::gycast::ai_cast_gyp(g, p, CardId(arg as u16))
}

fn torment_gy_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || g.active != Some(p) {
        return Ok(vec![]);
    }
    Ok(torment_gy_option(g, p, c).into_iter().collect())
}

/// the option to cast Torment of Hailfire c for the largest X (`go` is the play), the card being where the caller found it
fn torment_option(g: &Game, c: CardId, p: PlayerId, go: crate::hooks::PlanFn) -> Option<Opt> {
    // --- t3 lines: the Tier 3 Tergrid deck casts it too (Crypt Ghast, Cabal Coffers and Nykthos make a big X), and
    // Y'shtola too (2026-11-04: Cabal Coffers + Urborg package test)
    // and any deck whose plan file lists it in `plays` (the Sheoldred list, 2026-11-26)
    let seat = matches!(g.player(p).key, "yshtola" | crate::impls::t3_lines::TERGRID_KEY)
        || crate::ai::plan_data::plays(g, p, "Torment of Hailfire");
    if !seat {
        return None;
    }
    let x = torment_x(g, p, c)?;
    let (mut kills, mut loss, mut worth) = (0, 0, 0.0);
    for q in g.opps(p).collect::<Vec<_>>() {
        if g.player(q).life_locked {
            continue;
        }
        let (l, w) = torment_sim(g, q, x);
        if crate::engine::life::would_die(g, q, l) {
            kills += 1;
        }
        loss += l;
        worth += w;
    }
    if kills == 0 && (x < 4 || !late(g, p, c)) {
        return None;
    }
    let u = 1.5 + 0.1 * loss as f64 + 0.3 * worth + 7.0 * kills as f64;
    Some(Opt {
        utility: u,
        label: format!("Torment of Hailfire (X = {x})"),
        act: Some(Action::Plan { f: go, arg: c.0 as i64 }),
    })
}

fn torment_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) {
        return Ok(false);
    }
    let Some(x) = torment_x(g, p, c) else { return Ok(false) };
    if !crate::ai::brain::pay_x(g, p, c, x, 1, false)? {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx { x, ..Ctx::default() })?;
    Ok(true)
}

// ================================================================== Comet Storm
pub const COMET: &str = "Comet Storm";

/// one Comet Storm target: an opponent, or one of their creatures / planeswalkers
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tgt {
    Face(PlayerId),
    Perm(PermId),
}

/// what X damage to `t` is worth to p (<= 0: not worth a target), and whether it kills an opponent (`cast`: the Comet
/// Storm still to be cast, which an opponent may gain life from)
fn comet_score(g: &Game, p: PlayerId, t: Tgt, x: i32, cast: Option<CardId>) -> (f64, bool) {
    match t {
        Tgt::Face(q) => {
            let pl = g.player(q);
            if !pl.alive || pl.life_locked || crate::engine::life::prevents_damage(g, q, Some(p)) {
                (0.0, false)
            } else if {
                let gained = cast.map_or(0, |c| crate::ai::lethal::cast_gain(g, q, p, c));
                crate::engine::life::damage_kills(g, Some(p), None, q, x - gained)
            } {
                (100.0, true)
            } else {
                (0.25 * x as f64 * (25.0 / pl.life.max(1) as f64).min(2.0), false)
            }
        }
        Tgt::Perm(m) => {
            let pm = g.perm(m);
            if !pm.on_bf || pm.phased || untargetable(g, m) || (g.is_creature(m) && repl::no_damage(g, m)) {
                return (0.0, false);
            }
            let dies = match pm.loyalty {
                Some(l) if !g.is_creature(m) => l <= x,
                _ => g.is_creature(m) && etgh(g, m) <= x,
            };
            if dies && pval(g, m) >= 1.5 { (pval(g, m), false) } else { (0.0, false) }
        }
    }
}

/// the best `n` distinct targets for X damage: (target, score) in descending score, only worthwhile ones
fn comet_targets(g: &Game, p: PlayerId, x: i32, n: usize, cast: Option<CardId>) -> Vec<(Tgt, f64, bool)> {
    let mut all: Vec<(Tgt, f64, bool)> = vec![];
    for q in g.opps(p).collect::<Vec<_>>() {
        let (s, k) = comet_score(g, p, Tgt::Face(q), x, cast);
        if s > 0.0 && crate::engine::choice::target_opps(g, p).contains(&q) {
            all.push((Tgt::Face(q), s, k));
        }
        for &m in &g.player(q).perms {
            let (s, k) = comet_score(g, p, Tgt::Perm(m), x, cast);
            if s > 0.0 {
                all.push((Tgt::Perm(m), s, k));
            }
        }
    }
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    // one spell: a permanent is a target only when its ward can be paid with those before it
    let red = crate::cards::Colors::from_letters("R");
    all.retain(|t| !matches!(t.0, Tgt::Perm(m) if !crate::impls::common::may_target_colors(g, p, red, m)));
    let perms: Vec<PermId> = all.iter().filter_map(|t| if let Tgt::Perm(m) = t.0 { Some(m) } else { None }).collect();
    let paid = crate::engine::ward::pick_n(g, p, &perms, n);
    all.retain(|t| !matches!(t.0, Tgt::Perm(m) if !paid.contains(&m)));
    all.truncate(n);
    all
}

/// Multikicker {1}: choose any target, then another for each kick; X damage to each of them
fn comet_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let x = ctx.x.max(0);
    let n = 1 + ctx.kicks as usize;
    crate::glog!(g, "    Comet Storm (X = {x}, {} kick(s))", ctx.kicks);
    if crate::human::is_human(g, p) {
        // the targets the person chose as they cast it
        let ts: Vec<crate::human::Target> = ctx
            .perms
            .iter()
            .map(|&m| crate::human::Target::Perm(m))
            .chain(ctx.faces.iter().map(|&q| crate::human::Target::Player(q)))
            .collect();
        crate::engine::removal::at_once(g, |g| {
            for &m in &ctx.perms {
                if g.perm(m).on_bf && !crate::engine::damage::ward(g, p, m)? {
                    return Ok(());
                }
            }
            for t in ts {
                if g.over {
                    break;
                }
                let alive = match t {
                    crate::human::Target::Perm(m) => g.perm(m).on_bf,
                    crate::human::Target::Player(q) => g.player(q).alive,
                };
                if alive && x > 0 {
                    crate::human::choices::apply_damage(g, p, t, x, "Comet Storm", "burn")?;
                }
            }
            Ok(())
        })?;
        crate::engine::life::check_state(g)?;
        return Ok("gy");
    }
    // the AI picks its targets; with none worth hitting the first opponent still takes it
    let mut tg = comet_targets(g, p, x, n, None);
    if tg.is_empty() {
        if let Some(&q) = crate::engine::choice::target_opps(g, p).first() {
            tg.push((Tgt::Face(q), 0.0, false));
        }
    }
    // one damage event: the deaths are simultaneous
    crate::engine::removal::at_once(g, |g| {
        for &(t, _, _) in &tg {
            if let Tgt::Perm(m) = t {
                if g.perm(m).on_bf && !crate::engine::damage::ward(g, p, m)? {
                    return Ok(());
                }
            }
        }
        for (t, _, _) in tg {
            if g.over {
                break;
            }
            match t {
                Tgt::Face(q) => {
                    if g.player(q).alive && x > 0 {
                        crate::glog!(g, "      {} takes {x}", g.player(q).name);
                        lose_life(g, q, x, Some(p), "burn", None)?;
                    }
                }
                Tgt::Perm(m) if g.perm(m).on_bf && g.is_creature(m) => {
                    apply_removal(g, Some(p), m, &format!("dmg{x}"), None)?;
                }
                Tgt::Perm(m) if g.perm(m).on_bf => {
                    crate::engine::damage::planeswalker(g, p, None, m, x, None)?;
                }
                Tgt::Perm(_) => {}
            }
        }
        Ok(())
    })?;
    crate::engine::life::check_state(g)?;
    Ok("gy")
}

/// the mana worth keeping back from an X spell for ward {N}: none, or what the first few warded targets ask together
fn ward_reserves(g: &Game, p: PlayerId, spare: i32) -> Vec<i32> {
    let mut wards: Vec<i32> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter())
        .map(|&m| if g.perm(m).phased { 0 } else { crate::engine::ward::mana_ward(g, m) as i32 })
        .filter(|&w| w > 0)
        .collect();
    wards.sort_unstable();
    let mut out = vec![0];
    let mut sum = 0;
    for w in wards.into_iter().take(3) {
        sum += w;
        if sum < spare {
            out.push(sum);
        }
    }
    out
}

/// the AI's (X, kicks) for Comet Storm with all its mana: the split that scores best (kills first), ties to more X
fn comet_plan(g: &Game, p: PlayerId, c: CardId) -> Option<(i32, u32, f64, i32)> {
    // X and the kicks are both generic mana in the cost: `cost_of_x` prices their sum (a reducer applies to it)
    let spare = crate::ai::brain::max_x(g, p, c, 1, false);
    let mut best: Option<(i32, u32, f64, i32)> = None;
    // all of it, or with some kept back for the wards of what it aims at
    for keep in ward_reserves(g, p, spare) {
        for k in 0..(spare - keep).max(0) {
            let x = spare - keep - k;
            let paid = crate::engine::ward::once_paid(g, p, |g| crate::ai::brain::pay_x(g, p, c, x + k, 1, false));
            let Some(paid) = paid else { continue };
            let tg = comet_targets(&paid, p, x, 1 + k as usize, Some(c));
            let score: f64 = tg.iter().map(|t| t.1).sum();
            let kills = tg.iter().filter(|t| t.2).count() as i32;
            if best.is_none_or(|b| score > b.2) {
                best = Some((x, k as u32, score, kills));
            }
        }
    }
    best
}

/// Comet Storm for any deck holding it: on your turn (main phase) or at the end of an opponent's turn (so the mana is
/// free again): when it kills an opponent, or late when X >= 4 and it hits every opponent
fn comet_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let own = post.is_some() && g.active == Some(p);
    let eot = post.is_none() && g.active != Some(p);
    if !(own || eot) || !g.player(p).hand.contains(&c) {
        return Ok(vec![]);
    }
    let Some((x, k, score, kills)) = comet_plan(g, p, c) else { return Ok(vec![]) };
    let opps = g.opps(p).filter(|&q| g.player(q).alive).count();
    let all =
        comet_targets(g, p, x, 1 + k as usize, Some(c)).iter().filter(|t| matches!(t.0, Tgt::Face(_))).count() >= opps;
    if kills == 0 && (eot || x < 4 || !all || !late(g, p, c)) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.5 + 0.1 * score.min(100.0) + 7.0 * kills as f64,
        label: format!("Comet Storm (X = {x}, {k} kick(s))"),
        act: Some(Action::Plan { f: comet_go, arg: c.0 as i64 }),
    }])
}

fn comet_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) {
        return Ok(false);
    }
    let Some((x, k, _, _)) = comet_plan(g, p, c) else { return Ok(false) };
    if !crate::ai::brain::pay_x(g, p, c, x + k as i32, 1, false)? {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx { x, kicks: k, ..Ctx::default() })?;
    Ok(true)
}

// ================================================================== Dualcaster Mage
fn dualcaster_perm(g: &Game, p: PlayerId, cd: CardId) -> Option<PermId> {
    g.player(p).perms.iter().rev().copied().find(|&m| g.perm(m).cd == Some(cd) && g.perm(m).on_bf)
}

/// how much a copy of `spell` (cast by anyone) is worth to p
fn copy_worth(g: &Game, p: PlayerId, spell: CardId) -> f64 {
    match &*g.db.get(spell).name {
        "Exsanguinate" | TORMENT => 0.0, // Sauron's hand AI valued the copy of its own X drain (deleted 2026-11-01)
        _ => crate::impls::mine::spell_copy_value(g, p, spell),
    }
}

/// a spell was cast: flash Dualcaster Mage in from hand to copy it when the copy is worth {1}{R}{R}. `caster` is the
/// player who cast it (a copy is made for p either way).
fn dualcaster_copy(g: &mut Game, c: CardId, p: PlayerId, spell: CardId) -> Res {
    let sd = g.db.get(spell);
    if g.in_rtf || !g.player(p).hand.contains(&c) || !(sd.instant || sd.sorcery) || spell == c {
        return Ok(());
    }
    if copy_worth(g, p, spell) < 5.0 || !can_pay_spell(g, p, c, 1, "RR", false) {
        return Ok(());
    }
    g.in_rtf = true;
    let r = dualcaster_copy_go(g, c, p, spell);
    g.in_rtf = false;
    r
}

fn dualcaster_copy_go(g: &mut Game, c: CardId, p: PlayerId, spell: CardId) -> Res {
    let ctx = g.cur_cast.as_ref().filter(|x| x.0 == spell).map(|x| x.1.clone());
    let pay = |h: &mut Game| {
        let paid = pay_spell(h, p, c, 1, "RR", false)?;
        if paid {
            crate::glog!(h, "  {} flashes in Dualcaster Mage: copy {}", h.player(p).name, h.db.get(spell).name);
        }
        Ok(paid)
    };
    if !crate::engine::cast::cast_held(g, p, c, "hand", "hand", Ctx::default(), pay)?.resolved() {
        return Ok(()); // countered, or not cast
    }
    let Some(m) = dualcaster_perm(g, p, c) else { return Ok(()) };
    if trigger_window(g, p, Some(m), &format!("copy {}", g.db.get(spell).name), Some(5.0))? {
        copy_spell(g, p, spell, ctx.as_ref(), false)?;
    }
    Ok(())
}

// ================================================================== Sauron's cast priorities
// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, GRISHNAKH)?.etb = Some(grishnakh_etb);
    r.card(db, INVASION)?.attack = Some(invasion_attack);
    let c = r.card(db, TORMENT)?;
    c.resolve = Some(torment_resolve);
    c.hand_options = Some(torment_options);
    c.gy_options = Some(torment_gy_options); // --- gycast
    let c = r.card(db, COMET)?;
    c.resolve = Some(comet_resolve);
    c.hand_options = Some(comet_options);
    let c = r.card(db, DUALCASTER)?;
    c.hand_cast = Some(dualcaster_copy);
    c.hand_opp_cast = Some(dualcaster_copy);
    Ok(())
}
