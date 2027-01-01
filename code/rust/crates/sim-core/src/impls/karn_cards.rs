//! Threats, removal and wipes of JD's Karn, Legacy Reforged deck (2026-10-20). The audit verdicts are in
//! data/card_overrides.toml; each function's doc comment says how the card is modeled and what is left out.
//!
//! - **Wipes** (Nevinyrral's Disk, Oblivion Stone, Ratchet Bomb, All Is Dust): one rule per wipe, [`Wipe::hits`], read
//!   by both the AI's valuation ([`eval`]) and the resolution ([`run`]), so what the AI expects is what happens. All
//!   Is Dust is the `dust` kind of `sweepers.rs` (tag `wipe=dust`), so the usual wipe options cast it.
//! - **Static**: Darksteel Forge (indestructible artifacts, `grant_kw`), Platinum Angel (`t0_giada::cant_lose`),
//!   Ugin's cost reduction (`cost`), Liberator's flash (`engine::cast::grants_flash`), Blightsteel Colossus (infect
//!   in `engine/combat.rs`, shuffle-back in `engine::zones::to_zone_card`).
//! - **Creatures and artifacts**: Duplicant, Kuldotha Forgemaster, Mishra's Self-Replicator, Steel Overseer, Steel
//!   Hellkite, Triplicate Titan, Cityscape Leveler, Spine of Ish Sah, Portal to Phyrexia, Unstable Obelisk and Ugin.

use super::common::{WalkerAb, best_opp_nonland, make_powerstone, walker};
use crate::cards::{CardDb, Colors, Types};
use crate::engine::choice::{Slot, Spec, Tgt, TrigChoice};
use crate::engine::life::check_state;
use crate::engine::mana::{can_pay, pay};
use crate::engine::repl;
use crate::engine::stack::target_window;
use crate::engine::stack::{ability_run, ability_run_w, ability_window, trigger_window};
use crate::engine::values::{card_name, colors_of, epow, indestructible, ptypes, pval, untargetable};
use crate::engine::zones::{Enter, Tokens, die, enter, enter_token_copy, exile_perm, make_tokens, max_by};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, Val};
use crate::sym::Sym;
use crate::tag::Tag;

fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn name_of(g: &Game, m: PermId) -> &str {
    card_name(g, m).unwrap_or("token")
}

fn ability(utility: f64, label: &str, src: PermId, f: crate::hooks::AbilityFn, arg: i64) -> Opt {
    Opt { utility, label: label.into(), act: Some(Action::Ability { src, f, arg }) }
}

/// an artifact permanent (a token made as an artifact creature has "artifact" among its types)
pub fn is_art(g: &Game, m: PermId) -> bool {
    ptypes(g, m).has(Types::ARTIFACT)
}

/// every live nonland permanent, with its controller (lands are listed apart, in `Player::lands`)
fn all_perms(g: &Game) -> Vec<(PlayerId, PermId)> {
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().map(move |&m| (q.id, m)))
        .filter(|&(_, m)| live(g, m))
        .collect()
}

fn mv(g: &Game, m: PermId) -> i32 {
    crate::engine::values::mv_of(g, m) as i32
}

/// what losing m is worth: its value to removal, with a floor (a mana rock or a token still counts for something)
fn worth(g: &Game, m: PermId) -> f64 {
    let floor = if g.perm(m).token { 0.3 } else { 0.6 + 0.2 * mv(g, m).min(6) as f64 };
    pval(g, m).max(floor)
}

fn fate(g: &Game, m: PermId) -> i64 {
    g.perm(m).data.int(DataKey::Fate)
}

// ================================================================== the wipes
/// Which permanents a wipe hits.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wipe {
    /// Nevinyrral's Disk: destroy all artifacts, creatures and enchantments
    Disk,
    /// Oblivion Stone: destroy each nonland permanent without a fate counter
    Stone,
    /// Ratchet Bomb: destroy each nonland permanent with this mana value
    Bomb(i32),
    /// All Is Dust: each player sacrifices every coloured permanent
    Dust,
}

impl Wipe {
    pub fn label(self) -> &'static str {
        match self {
            Wipe::Disk => "Nevinyrral's Disk",
            Wipe::Stone => "Oblivion Stone",
            Wipe::Bomb(_) => "Ratchet Bomb",
            Wipe::Dust => "All Is Dust",
        }
    }

    /// does it hit m? (m is a live nonland permanent)
    pub fn hits(self, g: &Game, m: PermId) -> bool {
        match self {
            Wipe::Disk => is_art(g, m) || g.is_creature(m) || ptypes(g, m).has(Types::ENCHANTMENT),
            Wipe::Stone => fate(g, m) == 0,
            Wipe::Bomb(n) => mv(g, m) == n,
            Wipe::Dust => !colors_of(g, m).is_empty(),
        }
    }

    /// destroy (indestructible survives) or sacrifice (nothing survives)
    fn sacrifices(self) -> bool {
        self == Wipe::Dust
    }

    /// does it really remove m?
    pub fn removes(self, g: &Game, m: PermId) -> bool {
        self.hits(g, m) && (self.sacrifices() || !indestructible(g, m))
    }
}

/// what the opponents lose and what p loses to this wipe, `skip` (the wipe's own source, gone first) aside
pub fn eval(g: &Game, p: PlayerId, w: Wipe, skip: Option<PermId>) -> (f64, f64) {
    let (mut ol, mut ml) = (0.0, 0.0);
    for (q, m) in looked_at(g, w) {
        if Some(m) == skip || !w.removes(g, m) {
            continue;
        }
        let v = worth(g, m);
        if q == p {
            ml += if g.perm(m).is_cmd { v + 2.0 } else { v };
        } else {
            ol += v;
        }
    }
    (ol, ml)
}

/// what wipe `w` looks at: the nonland permanents, and for the Disk ("all artifacts ... and enchantments") the lands that are either
fn looked_at(g: &Game, w: Wipe) -> Vec<(PlayerId, PermId)> {
    let mut out = all_perms(g);
    if w == Wipe::Disk {
        out.extend(crate::engine::removal::typed_lands(g));
    }
    out
}

/// the utility of a wipe with this swing (on brain.wipe_options' scale)
fn wipe_util(ol: f64, ml: f64) -> f64 {
    (ol - 1.2 * ml) / 2.2 - 2.0
}

/// resolve the wipe for p: every permanent it hits, all at once (Python's `apply_wipe` framing)
pub fn run(g: &mut Game, p: PlayerId, w: Wipe, skip: Option<PermId>) -> Res {
    crate::glog!(g, "    {} resolves", w.label());
    g.batch += 1; // creatures destroyed together die simultaneously
    let prev_batch = g.cur_batch.replace(g.batch);
    let prev = g.destroyer.replace(p);
    g.resolving += 1;
    let r = run_inner(g, p, w, skip);
    g.cur_batch = prev_batch;
    g.destroyer = prev;
    g.resolving -= 1;
    r?;
    if g.resolving == 0 && !g.trig_queue.is_empty() {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

fn run_inner(g: &mut Game, _p: PlayerId, w: Wipe, skip: Option<PermId>) -> Res {
    let doomed: Vec<PermId> =
        looked_at(g, w).into_iter().map(|x| x.1).filter(|&m| Some(m) != skip && w.hits(g, m)).collect();
    for m in doomed {
        if g.over {
            break;
        }
        if live(g, m) {
            let nm = name_of(g, m).to_string();
            let q = g.perm(m).owner;
            if g.player(q).lands.contains(&m) && !g.player(q).perms.contains(&m) {
                crate::impls::fixes::destroy_land(g, q, m)?;
                continue;
            }
            die(g, m, if w.sacrifices() { "sac" } else { "destroy" })?;
            if !g.perm(m).on_bf {
                crate::glog!(g, "      {} ({}) is removed by {}", nm, g.player(g.perm(m).owner).name, w.label());
            }
        }
    }
    if w == Wipe::Stone {
        for (_, m) in all_perms(g) {
            g.perm_mut(m).data.remove(DataKey::Fate); // remove all fate counters from all permanents
        }
    }
    check_state(g)
}

/// All Is Dust, as `sweepers.rs` calls it (the `dust` kind): what the opponents lose, what the caster loses
pub fn dust_eval(g: &Game, p: PlayerId) -> (f64, f64, Option<PlayerId>) {
    let (ol, ml) = eval(g, p, Wipe::Dust, None);
    (ol, ml, None)
}

pub fn dust_resolve(g: &mut Game, p: PlayerId) -> Res {
    run(g, p, Wipe::Dust, None)
}

pub fn dust_hits(g: &Game, m: PermId) -> bool {
    Wipe::Dust.hits(g, m)
}

// ------------------------------------------------------------------ Nevinyrral's Disk
/// it enters tapped
fn disk_enters(g: &mut Game, _p: PlayerId, m: PermId) -> Res {
    g.perm_mut(m).tapped = true;
    Ok(())
}

fn disk_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || owner(g, src) != p || !live(g, src) || g.perm(src).tapped || crate::human::is_human(g, p) {
        return Ok(vec![]);
    }
    if !crate::engine::mana::can_pay_tapping(g, p, &[src], 1, "") {
        return Ok(vec![]);
    }
    let (ol, ml) = eval(g, p, Wipe::Disk, None);
    let u = wipe_util(ol, ml);
    if ol < 4.0 || u < 0.8 {
        return Ok(vec![]);
    }
    Ok(vec![ability(u.min(9.0), "Nevinyrral's Disk", src, disk_go, 0)])
}

/// {1}, {T}: destroy all artifacts, creatures and enchantments
pub(crate) fn disk_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src)
        || owner(g, src) != p
        || g.perm(src).tapped
        || !crate::engine::reserve::pay_tapping(g, p, &[src], 1, "")?
    {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    // (the ability on the stack with its copies: a person's Rings of Brighthearth / Peter Parker's Camera)
    ability_run(g, p, Some(src), None, "destroy all artifacts, creatures and enchantments", Some(8.0), None, |g| {
        run(g, p, Wipe::Disk, None)
    })?;
    Ok(true)
}

// ------------------------------------------------------------------ Oblivion Stone
/// the best permanent of p's to put a fate counter on (the one that is worth most, not already marked)
fn fate_target(g: &Game, p: PlayerId, src: PermId) -> Option<PermId> {
    let cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| m != src && live(g, m) && fate(g, m) == 0 && worth(g, m) >= 1.5)
        .collect();
    max_by(&cands, |m| worth(g, m))
}

/// the swing the Stone's wipe would have now (its own sacrifice aside)
fn stone_swing(g: &Game, p: PlayerId, src: PermId) -> (f64, f64) {
    eval(g, p, Wipe::Stone, Some(src))
}

fn stone_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || owner(g, src) != p || !live(g, src) || g.perm(src).tapped || crate::human::is_human(g, p) {
        return Ok(vec![]);
    }
    let mut out = vec![];
    let (ol, ml) = stone_swing(g, p, src);
    let u = wipe_util(ol, ml);
    if crate::engine::mana::can_pay_tapping(
        g,
        p,
        &[src],
        crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 5, 0),
        "",
    ) && ol >= 5.0
        && u >= 0.8
    {
        out.push(ability(u.min(9.0), "Oblivion Stone (destroy)", src, stone_wipe, 0));
    }
    // a fate counter on our best permanent, when the wipe would be good with it (this turn's mana is spare)
    if crate::engine::mana::can_pay_tapping(
        g,
        p,
        &[src],
        crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 4, 0),
        "",
    ) && let Some(t) = fate_target(g, p, src)
    {
        let (ol2, ml2) = {
            let held = fate(g, t);
            let (ol, _) = (ol, ml);
            let _ = held;
            let ml2 = ml - if indestructible(g, t) { 0.0 } else { worth(g, t) };
            (ol, ml2)
        };
        let u2 = wipe_util(ol2, ml2);
        if ol2 >= 5.0 && u2 > u + 0.3 && u2 >= 0.8 {
            out.push(ability(0.6 + 0.4 * u2.min(5.0), "Oblivion Stone (fate counter)", src, stone_mark, t.0 as i64));
        }
    }
    Ok(out)
}

/// {4}, {T}: put a fate counter on target permanent
pub(crate) fn stone_mark(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let t = PermId(arg as u32);
    if !live(g, src)
        || owner(g, src) != p
        || g.perm(src).tapped
        || !live(g, t)
        || !crate::engine::reserve::pay_tapping(
            g,
            p,
            &[src],
            crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 4, 0),
            "",
        )?
    {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    let at = std::cell::Cell::new(t);
    ability_run_w(
        g,
        p,
        Some(src),
        None,
        "fate counter",
        None,
        crate::engine::stack::aim_cell(&at, crate::engine::stack::rule::permanent),
        0.0,
        |g, is_copy| {
            let mut t = at.get();
            if is_copy && crate::human::is_human(g, p) {
                // "you may choose a new target for the copy"
                let now = crate::human::karn::targets(g, p);
                let prompt = "The copy of Oblivion Stone's ability: a fate counter on which permanent?";
                if !now.is_empty()
                    && let Some(x) =
                        crate::human::cards::pick_perm(g, p, "target", prompt, &now, Some("keep the target"))?
                {
                    t = x;
                }
            }
            if live(g, t) {
                let n = fate(g, t) + 1;
                g.perm_mut(t).data.set(DataKey::Fate, Val::Int(n));
                crate::glog!(g, "    a fate counter on {} (Oblivion Stone)", name_of(g, t));
            }
            Ok(())
        },
    )?;
    Ok(true)
}

/// {5}, {T}, sacrifice: destroy each nonland permanent without a fate counter, then remove all fate counters
pub(crate) fn stone_wipe(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src)
        || owner(g, src) != p
        || g.perm(src).tapped
        || !crate::engine::reserve::pay_tapping(
            g,
            p,
            &[src],
            crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 5, 0),
            "",
        )?
    {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    die(g, src, "sac")?;
    ability_run(
        g,
        p,
        Some(src),
        None,
        "destroy each nonland permanent without a fate counter",
        Some(8.0),
        None,
        |g| run(g, p, Wipe::Stone, Some(src)),
    )?;
    Ok(true)
}

// ------------------------------------------------------------------ Ratchet Bomb
pub(crate) fn charges(g: &Game, m: PermId) -> i32 {
    g.perm(m).data.int(DataKey::Charge) as i32
}

/// the best wipe score the Bomb can reach with n counters, n from its count up to four more
fn bomb_plan(g: &Game, p: PlayerId, src: PermId) -> (i32, f64, f64) {
    let c = charges(g, src);
    let mut best = (c, 0.0, 0.0);
    let mut best_u = f64::NEG_INFINITY;
    for n in c..=(c + 4).min(9) {
        let (ol, ml) = eval(g, p, Wipe::Bomb(n), Some(src));
        let u = wipe_util(ol, ml) - 0.4 * (n - c) as f64; // each turn of waiting costs
        if ol >= 3.0 && u > best_u {
            best_u = u;
            best = (n, ol, ml);
        }
    }
    best
}

fn bomb_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || owner(g, src) != p || !live(g, src) || g.perm(src).tapped || crate::human::is_human(g, p) {
        return Ok(vec![]);
    }
    let c = charges(g, src);
    let (n, ol, ml) = bomb_plan(g, p, src);
    let u = wipe_util(ol, ml);
    let mut out = vec![];
    if n == c && ol >= 3.0 && u >= 0.8 {
        out.push(ability(u.min(9.0), &format!("Ratchet Bomb (destroy mana value {c})"), src, bomb_blow, 0));
    } else if n > c || c < 3 {
        // wind it up: it is a free tap, and a bomb is only useful with the right count
        out.push(ability(0.7, "Ratchet Bomb (charge counter)", src, bomb_tick, 0));
    }
    Ok(out)
}

/// {T}: put a charge counter on it
pub(crate) fn bomb_tick(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src) || owner(g, src) != p || g.perm(src).tapped {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    ability_run(g, p, Some(src), None, "charge counter", None, None, |g| {
        if live(g, src) {
            let n = charges(g, src) + 1;
            g.perm_mut(src).data.set(DataKey::Charge, Val::Int(n as i64));
            crate::glog!(g, "    Ratchet Bomb has {n} charge counter(s)");
        }
        Ok(())
    })?;
    Ok(true)
}

/// {T}, sacrifice: destroy each nonland permanent with mana value equal to the charge counters
pub(crate) fn bomb_blow(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src) || owner(g, src) != p || g.perm(src).tapped {
        return Ok(false);
    }
    let n = charges(g, src);
    g.perm_mut(src).tapped = true;
    die(g, src, "sac")?;
    let what = format!("destroy each nonland permanent with mana value {n}");
    ability_run(g, p, Some(src), None, &what, Some(7.0), None, |g| run(g, p, Wipe::Bomb(n), Some(src)))?;
    Ok(true)
}

// ================================================================== static effects
/// **Darksteel Forge** (Full): artifacts you control have indestructible (`indestructible` reads `grant_kw`).
fn forge_kw(g: &Game, src: Src, m: PermId, kw: Sym) -> bool {
    kw == "indestructible" && owner(g, src) == g.perm(m).owner && is_art(g, m)
}

/// is p's Platinum Angel (or another source) keeping p in the game: `t0_giada::cant_lose` asks this
pub fn angel_holds(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| live(g, m) && !g.perm(m).neutered && &*g.perm(m).name == "Platinum Angel")
}

/// **Ugin, the Ineffable**: colourless spells you cast cost {2} less
fn ugin_cost(g: &Game, src: Src, caster: PlayerId, c: CardId) -> i32 {
    let d = g.db.get(c);
    if caster == owner(g, src) && !d.land && d.colors.is_empty() && d.phyrexian.is_empty() { -2 } else { 0 }
}

/// **Liberator, Urza's Battlethopter**: you may cast colourless spells and artifact spells as though they had flash
/// (`engine::cast::grants_flash` asks this)
pub fn liberator_flash(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    !d.land
        && (d.types.has(Types::ARTIFACT) || d.colors.is_empty())
        && g.player(p).perms.iter().any(|&m| live(g, m) && !g.perm(m).neutered && &*g.perm(m).name == LIBERATOR)
}

const LIBERATOR: &str = "Liberator, Urza's Battlethopter";

/// Liberator: whenever you cast a spell, if the mana spent is greater than its power, +1/+1 counter on it
fn liberator_cast(g: &mut Game, src: Src, p: PlayerId, c: CardId) -> Res {
    let spent = crate::engine::cast::mana_spent_on(g, c) as i32; // the mana the payment spent
    if p != owner(g, src) || !live(g, src) || spent <= epow(g, src) {
        return Ok(());
    }
    if trigger_window(g, p, Some(src), "+1/+1 counter", Some(2.0))? && live(g, src) {
        repl::put_plus(g, src, 1);
        crate::glog!(g, "    Liberator grows (+1/+1 counter)");
    }
    Ok(())
}

/// **Blightsteel Colossus**'s infect: combat damage to a player is that many poison counters instead of life loss.
/// Called by `engine/combat.rs` for a creature with infect; true if it was applied.
pub fn infect_hit(g: &mut Game, a: PermId, d: PlayerId, dmg: i32) -> Res {
    // the poison step (Stage C): Melira stops them, Vorinclex doubles or halves them
    repl::give_poison(g, g.perm(a).owner, d, dmg.max(0), repl::Path::POISON);
    crate::glog!(
        g,
        "    {} deals {} to {}: {} poison counters (infect)",
        name_of(g, a),
        dmg,
        g.player(d).name,
        g.player(d).poison
    );
    check_state(g)
}

/// a card that is revealed and shuffled into its owner's library instead of going to a graveyard (Blightsteel Colossus,
/// Darksteel Colossus). The replacement itself is in `zones::put_in_gy`, `zones::to_zone_card` and `zones::die`.
pub fn shuffles_back(g: &Game, cd: CardId) -> bool {
    matches!(&*g.db.get(cd).name, "Blightsteel Colossus" | "Darksteel Colossus")
}

// ================================================================== Steel Overseer
fn art_creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| live(g, m) && g.is_creature(m) && is_art(g, m)).collect()
}

fn overseer_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || owner(g, src) != p || g.active != Some(p) || !live(g, src) {
        return Ok(vec![]);
    }
    let x = g.perm(src);
    if x.tapped || x.sick || crate::human::is_human(g, p) {
        return Ok(vec![]);
    }
    let n = art_creatures(g, p).len();
    Ok(vec![ability(1.2 + 0.4 * n as f64, "Steel Overseer", src, overseer_go, 0)])
}

/// {T}: put a +1/+1 counter on each artifact creature you control
pub(crate) fn overseer_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    let x = g.perm(src);
    if !live(g, src) || owner(g, src) != p || x.tapped || x.sick {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    ability_run(g, p, Some(src), None, "+1/+1 counter on each artifact creature", None, None, |g| {
        let ms = art_creatures(g, p);
        for &m in &ms {
            repl::put_plus(g, m, 1);
        }
        crate::glog!(g, "    Steel Overseer: +1/+1 counter on {} artifact creature(s)", ms.len());
        g.bf_ver += 1;
        Ok(())
    })?;
    Ok(true)
}

// ================================================================== Triplicate Titan
/// When it dies: three 3/3 colourless Golem artifact creature tokens, one with flying, one with vigilance and one with
/// trample.
fn titan_dies(g: &mut Game, src: Src, _m: PermId, _cause: Sym) -> Res {
    let p = g.perm(src).orig;
    if !trigger_window(g, p, Some(src), "three 3/3 Golems", Some(5.0))? {
        return Ok(());
    }
    for kind in 0..3 {
        let mut spec = Tokens::new(1, 3);
        spec.tgh = Some(3);
        spec.color = Some(Colors::NONE);
        spec.types = vec!["golem", "artifact"];
        spec.fly = kind == 0;
        if kind == 2 {
            spec.data.set(DataKey::Kws, Val::List(vec![Val::Str("trample")]));
        }
        for m in make_tokens(g, p, spec)? {
            if kind == 1 {
                g.perm_mut(m).vig = true;
            }
        }
    }
    Ok(())
}

// ================================================================== Duplicant
/// Imprint: when it enters, you may exile target nontoken creature; it has that card's power, toughness and creature
/// types. The AI exiles the opposing creature that is worth most (worth 3 or more).
fn duplicant_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let p = owner(g, src);
    if m != src {
        return Ok(());
    }
    let pick = |g: &Game| {
        super::common::best_opp_creature(g, p, |x| !g.perm(x).token && g.perm(x).cd.is_some())
            .filter(|&t| pval(g, t) >= 3.0)
    };
    if pick(g).is_none() || !trigger_window(g, p, Some(src), "exile a nontoken creature", Some(6.0))? {
        return Ok(());
    }
    let Some(t) = pick(g) else { return Ok(()) };
    let cd = g.perm(t).cd.unwrap();
    let (pw, th) = {
        let d = g.db.get(cd);
        (d.pow, d.tgh)
    };
    let types: Vec<Sym> = g.db.get(cd).subtypes.iter().map(|s| crate::sym::intern(s)).collect();
    crate::glog!(g, "    Duplicant exiles {}", name_of(g, t));
    exile_perm(g, t)?;
    if live(g, src) && g.player(g.perm(t).orig).exile.contains(&cd) {
        let x = g.perm_mut(src);
        x.pow = pw;
        x.tgh = th;
        for ty in types {
            if !x.ttypes.contains(&ty) {
                x.ttypes.push(ty);
            }
        }
        x.data.set(DataKey::Imprint, Val::Card(cd));
        g.bf_ver += 1;
    }
    Ok(())
}

// ================================================================== Kuldotha Forgemaster
/// the artifact card in p's library the Forgemaster would fetch (the most powerful), with its value
fn forge_pick(g: &Game, p: PlayerId) -> Option<(CardId, f64)> {
    let lib: Vec<CardId> = crate::engine::zones::searchable(g, p)
        .into_iter()
        .filter(|&c| g.db.get(c).types.has(Types::ARTIFACT))
        .collect();
    let v = |c: CardId| {
        let d = g.db.get(c);
        (d.bomb as f64).max(0.6 * d.cmc as f64)
    };
    let c = max_by(&lib, v)?;
    Some((c, v(c)))
}

/// what sacrificing m costs the Forgemaster: a token or a cheap rock is nearly free, a creature costs its size
fn fodder_cost(g: &Game, m: PermId) -> f64 {
    if g.perm(m).token {
        return 0.2;
    }
    0.4 + 0.25 * mv(g, m) as f64 + if g.is_creature(m) { 0.3 * epow(g, m).max(0) as f64 } else { 0.0 }
}

/// the three artifacts to sacrifice: the cheapest ones that are not the Forgemaster or the commander
fn forge_fodder(g: &Game, p: PlayerId, src: PermId) -> Vec<PermId> {
    let mut v: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| m != src && live(g, m) && is_art(g, m) && !g.perm(m).is_cmd && !g.perm(m).phased)
        .collect();
    v.sort_by(|&a, &b| fodder_cost(g, a).total_cmp(&fodder_cost(g, b)));
    v.truncate(3);
    v
}

fn forgemaster_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || owner(g, src) != p || g.active != Some(p) || !live(g, src) {
        return Ok(vec![]);
    }
    let x = g.perm(src);
    if x.tapped || x.sick || crate::human::is_human(g, p) {
        return Ok(vec![]);
    }
    let fodder = forge_fodder(g, p, src);
    let Some((_, v)) = forge_pick(g, p) else { return Ok(vec![]) };
    if fodder.len() < 3 {
        return Ok(vec![]);
    }
    let cost: f64 = fodder.iter().map(|&m| fodder_cost(g, m)).sum();
    let swing = v - 0.8 * cost;
    if swing < 2.0 {
        return Ok(vec![]);
    }
    Ok(vec![ability((swing / 2.0).clamp(1.0, 8.0), "Kuldotha Forgemaster", src, forgemaster_go, 0)])
}

/// {T}, sacrifice three artifacts: search your library for an artifact card, put it onto the battlefield, then shuffle
fn forgemaster_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    let x = g.perm(src);
    if !live(g, src) || owner(g, src) != p || x.tapped || x.sick {
        return Ok(false);
    }
    let fodder = forge_fodder(g, p, src);
    let Some((c, _)) = forge_pick(g, p) else { return Ok(false) };
    if fodder.len() < 3 {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    for &m in &fodder {
        die(g, m, "sac")?;
    }
    if ability_window(g, p, Some(src), "search for an artifact", Some(6.0), None)? {
        let seen = crate::engine::zones::searchable(g, p);
        let c = if seen.contains(&c) { Some(c) } else { forge_pick(g, p).map(|x| x.0) };
        let it = |_: &Game, x: CardId| Some(x) == c;
        let got = crate::engine::zones::search_cards(g, p, 1, "Kuldotha Forgemaster", &it, &mut |_, cs| cs.to_vec())?;
        for c in got {
            crate::glog!(g, "    Kuldotha Forgemaster fetches {}", g.db.get(c).name);
            enter(g, p, c, Enter::default())?;
        }
    }
    Ok(true)
}

// ================================================================== Mishra's Self-Replicator
const REPLICATOR: &str = "Mishra's Self-Replicator";

fn historic(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    d.types.has(Types::ARTIFACT) || d.tag(Tag::Leg) || d.has_subtype("saga")
}

/// Whenever you cast a historic spell, you may pay {1}: create a token that's a copy of this creature. Every copy
/// triggers for the spell (the AI pays whenever it can).
fn replicator_cast(g: &mut Game, src: Src, p: PlayerId, c: CardId) -> Res {
    let human = crate::human::is_human(g, p);
    if p != owner(g, src)
        || !live(g, src)
        || !historic(g, c)
        || !(if human { crate::human::mana::available(g, p) >= 1 } else { can_pay(g, p, 1, "", false) })
    {
        return Ok(());
    }
    if g.perm(src).token && g.player(p).perms.iter().filter(|&&m| g.perm(m).token).count() >= 30 {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "pay {1}: copy Mishra's Self-Replicator", Some(3.0))? || !live(g, src) {
        return Ok(());
    }
    if human {
        // "you may pay {1}": the person decides (the AI pays whenever it can)
        let prompt = Some("Mishra's Self-Replicator: pay {1} to create a token that's a copy of it?".to_string());
        if !crate::human::mana::pay_tax_ask(g, p, 1, "Mishra's Self-Replicator", prompt)?.ok() {
            return Ok(());
        }
    } else if !pay(g, p, 1, "", false)?.ok() {
        return Ok(());
    }
    let cd = g.db.id(REPLICATOR).expect("Mishra's Self-Replicator");
    if enter_token_copy(g, p, cd)?.is_some() {
        crate::glog!(g, "    {} pays {{1}}: a copy of Mishra's Self-Replicator", g.player(p).name);
    }
    Ok(())
}

// ================================================================== Portal to Phyrexia
/// When it enters, each opponent sacrifices three creatures of their choice (their three least valuable).
fn portal_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let p = owner(g, src);
    if m != src || !trigger_window(g, p, Some(src), "each opponent sacrifices three creatures", Some(8.0))? {
        return Ok(());
    }
    for q in g.opps(p).collect::<Vec<_>>() {
        if crate::human::is_human(g, q) {
            for i in 1..=3 {
                crate::engine::zones::edict_nth(g, q, false, i, 3)?; // the person chooses
            }
            continue;
        }
        let mut cs: Vec<PermId> =
            g.player(q).perms.iter().copied().filter(|&x| live(g, x) && g.is_creature(x)).collect();
        cs.sort_by(|&a, &b| pval(g, a).total_cmp(&pval(g, b)));
        for x in cs.into_iter().take(3) {
            crate::glog!(g, "    {} sacrifices {} (Portal to Phyrexia)", g.player(q).name, name_of(g, x));
            die(g, x, "sac")?;
        }
    }
    Ok(())
}

/// the creature card to reanimate: the best in any graveyard, with the graveyard's owner
fn portal_pick(g: &Game, p: PlayerId) -> Option<(CardId, PlayerId)> {
    let mut cands: Vec<(CardId, PlayerId)> = vec![];
    for q in g.players.iter().filter(|q| q.alive || q.id == p) {
        for &c in &q.gy {
            if g.db.get(c).creature {
                cands.push((c, q.id));
            }
        }
    }
    let v = |&(c, _): &(CardId, PlayerId)| {
        let d = g.db.get(c);
        (d.bomb as f64).max(1.0 + 0.5 * d.pow as f64).max(0.4 * d.cmc as f64)
    };
    max_by(&cands, |x| v(&x))
}

/// At the beginning of your upkeep, put target creature card from a graveyard onto the battlefield under your
/// control. It's a Phyrexian in addition to its other types.
fn portal_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != owner(g, src) || !live(g, src) || portal_pick(g, p).is_none() {
        return Ok(());
    }
    let found = |g: &Game| -> Vec<Tgt> {
        let pls = g.players.iter().filter(|q| q.alive || q.id == p);
        pls.flat_map(|q| q.gy.iter().filter(|&&c| g.db.get(c).creature).map(move |&c| Tgt::Card(c, q.id))).collect()
    };
    let legal = |g: &Game, t: Tgt| found(g).contains(&t);
    let prompt = "Portal to Phyrexia: put which creature card onto the battlefield?";
    let slot = Slot::one(prompt, &found, &legal);
    let ai = |g: &Game| portal_pick(g, p).map(|(c, o)| TrigChoice::of(Tgt::Card(c, o)));
    let what = "reanimate a creature from a graveyard";
    let Some(ch) = target_window(g, p, Some(src), what, Some(6.0), &Spec::single(&slot), &ai)? else {
        return Ok(());
    };
    let Some((c, o)) = ch.targets.first().and_then(|&(_, t)| if let Tgt::Card(c, o) = t { Some((c, o)) } else { None })
    else {
        return Ok(());
    };
    let pl = g.player_mut(o);
    let Some(i) = pl.gy.iter().position(|&x| x == c) else { return Ok(()) };
    pl.gy.remove(i);
    let how = Enter { orig: (o != p).then_some(o), ..Enter::default() };
    let m = enter(g, p, c, how)?;
    let ty: Sym = "phyrexian";
    if !g.perm(m).ttypes.contains(&ty) {
        g.perm_mut(m).ttypes.push(ty);
    }
    crate::glog!(
        g,
        "    Portal to Phyrexia returns {} to the battlefield under {}'s control",
        name_of(g, m),
        g.player(p).name
    );
    Ok(())
}

// ================================================================== Spine of Ish Sah
/// When it enters, destroy target permanent: the opposing permanent worth most (3 or more).
fn spine_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let p = owner(g, src);
    if m != src {
        return Ok(());
    }
    if crate::human::is_human(g, p) {
        return crate::human::karn::spine_enters(g, src); // the person chooses the permanent
    }
    let pick = |g: &Game| best_opp_nonland(g, p, |x| !indestructible(g, x)).filter(|&t| pval(g, t) >= 2.0);
    if pick(g).is_none() || !trigger_window(g, p, Some(src), "destroy target permanent", Some(6.0))? {
        return Ok(());
    }
    if let Some(t) = pick(g) {
        crate::engine::removal::apply_removal(g, Some(p), t, "destroy", g.perm(src).cd)?;
    }
    Ok(())
}

/// When it is put into a graveyard from the battlefield, return it to its owner's hand.
fn spine_dies(g: &mut Game, src: Src, _m: PermId, _cause: Sym) -> Res {
    let o = g.perm(src).orig;
    let Some(cd) = g.perm(src).cd else { return Ok(()) };
    if g.perm(src).token || !g.player(o).gy.contains(&cd) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "return to its owner's hand", Some(3.0))? {
        return Ok(());
    }
    let pl = g.player_mut(o);
    if let Some(i) = pl.gy.iter().position(|&x| x == cd) {
        pl.gy.remove(i);
        pl.hand.push(cd);
        crate::glog!(g, "    Spine of Ish Sah returns to {}'s hand", g.player(o).name);
    }
    Ok(())
}

// ================================================================== Unstable Obelisk
/// the permanent {7}, {T}, sacrifice destroys: the opposing permanent worth most (4 or more)
fn obelisk_target(g: &Game, p: PlayerId) -> Option<PermId> {
    best_opp_nonland(g, p, |x| !indestructible(g, x)).filter(|&t| pval(g, t) >= 4.0)
}

fn obelisk_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || owner(g, src) != p || !live(g, src) || g.perm(src).tapped || crate::human::is_human(g, p) {
        return Ok(vec![]);
    }
    let Some(t) = obelisk_target(g, p) else { return Ok(vec![]) };
    if !crate::engine::mana::can_pay_tapping(
        g,
        p,
        &[src],
        crate::impls::t45_urza_yawgmoth::act_cost(g, p, src, 7, 0),
        "",
    ) {
        return Ok(vec![]);
    }
    Ok(vec![ability(0.5 + 0.35 * pval(g, t).min(9.0), "Unstable Obelisk", src, obelisk_go, 0)])
}

/// {7}, {T}, sacrifice: destroy target permanent
fn obelisk_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src) || owner(g, src) != p || g.perm(src).tapped {
        return Ok(false);
    }
    let Some(t) = obelisk_target(g, p) else { return Ok(false) };
    if !crate::engine::reserve::pay_tapping(
        g,
        p,
        &[src],
        crate::impls::t45_urza_yawgmoth::act_cost(g, p, src, 7, 0),
        "",
    )? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    die(g, src, "sac")?;
    let mut t = t;
    if ability_window(
        g,
        p,
        Some(src),
        "destroy target permanent",
        Some(6.0),
        crate::engine::stack::aim(&mut t, crate::engine::stack::rule::permanent),
    )? && live(g, t)
        && !untargetable(g, t)
    {
        crate::engine::removal::apply_removal(g, Some(p), t, "destroy", None)?;
    }
    Ok(true)
}

// ================================================================== Steel Hellkite
const HELLKITE: &str = "Steel Hellkite";

/// the players this Hellkite dealt combat damage to this turn
pub(crate) fn hit_players(g: &Game, m: PermId) -> Vec<PlayerId> {
    match g.perm(m).data.get(DataKey::Hit) {
        Some(Val::List(v)) => {
            let st = g.turn_stamp();
            let mut out = vec![];
            for x in v.chunks(2) {
                if let [Val::Stamp(s), Val::Player(q)] = x
                    && *s == st
                {
                    out.push(*q);
                }
            }
            out
        }
        _ => vec![],
    }
}

/// combat damage dealt by the Hellkite to a player: remember it for the turn
fn hellkite_hit(g: &mut Game, src: Src, _p: PlayerId, a: PermId, d: PlayerId, _dmg: i32) -> Res {
    if a != src {
        return Ok(());
    }
    let st = g.turn_stamp();
    let mut v: Vec<Val> = match g.perm(src).data.get(DataKey::Hit) {
        Some(Val::List(v)) => v.chunks(2).filter(|c| c.first() == Some(&Val::Stamp(st))).flatten().cloned().collect(),
        _ => vec![],
    };
    v.push(Val::Stamp(st));
    v.push(Val::Player(d));
    g.perm_mut(src).data.set(DataKey::Hit, Val::List(v));
    Ok(())
}

/// how good {X} is for the Hellkite now: the best X, its opponents' loss and our own
fn hellkite_plan(g: &Game, p: PlayerId, src: PermId) -> Option<(i32, f64, f64)> {
    let hit = hit_players(g, src);
    if hit.is_empty() {
        return None;
    }
    let mut best: Option<(i32, f64, f64)> = None;
    for x in 0..=9 {
        let (mut ol, mut ml) = (0.0, 0.0);
        for (q, m) in all_perms(g) {
            if !hit.contains(&q) || mv(g, m) != x || indestructible(g, m) {
                continue;
            }
            if q == p {
                ml += worth(g, m);
            } else {
                ol += worth(g, m);
            }
        }
        if ol > 0.0 && (ol - 1.2 * ml) > best.map_or(0.0, |b| b.1 - 1.2 * b.2) {
            best = Some((x, ol, ml));
        }
    }
    best
}

fn hellkite_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || owner(g, src) != p || !live(g, src) || crate::human::is_human(g, p) {
        return Ok(vec![]);
    }
    if g.perm(src).data.get(DataKey::Used) == Some(&Val::Stamp(g.turn_stamp())) {
        return Ok(vec![]);
    }
    let Some((x, ol, ml)) = hellkite_plan(g, p, src) else { return Ok(vec![]) };
    if !can_pay(g, p, x as u32, "", false) {
        return Ok(vec![]);
    }
    let u = (ol - 1.2 * ml) / 2.0 - 0.5;
    if u < 0.8 {
        return Ok(vec![]);
    }
    Ok(vec![ability(u.min(8.0), &format!("Steel Hellkite (X={x})"), src, hellkite_go, x as i64)])
}

/// `{2}: this creature gets +1/+0 until end of turn.` The AI pumps an unblocked attacking Hellkite (after blockers are
/// declared, `engine::combat::resolve_blocks`) when the pumps make the attack lethal: the unblocked damage of the whole
/// attack plus one for each {2} it can pay reaches the defender's life. (Attacks on a planeswalker are left alone.)
pub fn hellkite_pump_lethal(
    g: &mut Game,
    p: PlayerId,
    atk: &[PermId],
    d: PlayerId,
    assign: &[(PermId, PermId)],
    to_walker: &[(PermId, PermId)],
) -> Res {
    if crate::human::is_human(g, p) || g.over || !g.player(d).alive {
        return Ok(());
    }
    let unblocked = |g: &Game, m: PermId| {
        live(g, m) && g.perm(m).owner == p && !assign.iter().any(|x| x.0 == m) && !to_walker.iter().any(|x| x.0 == m)
    };
    let Some(h) = atk.iter().copied().find(|&m| {
        unblocked(g, m)
            && &*g.perm(m).name == HELLKITE
            && !g.perm(m).neutered
            && !crate::cardcode::ability_locked(g, m, p)
    }) else {
        return Ok(());
    };
    let hits: Vec<PermId> = atk.iter().copied().filter(|&m| unblocked(g, m)).collect();
    let need = g.player(d).life - crate::engine::combat::dealt_by(g, &hits, d);
    let pump_cost = |g: &Game| crate::impls::t45_urza_yawgmoth::act_cost(g, p, h, 2, 0); // {2}, less with a Power Artifact on it
    if need <= 0 || g.player(d).life_locked || need as u32 > crate::engine::mana::total_mana(g, p, false) / pump_cost(g)
    {
        return Ok(()); // already lethal, or the pumps can't reach it
    }
    for _ in 0..need {
        // the table answers between pumps (an Aura destroyed in response): each pump costs what it costs now
        let pump = pump_cost(g);
        if !can_pay(g, p, pump, "", false) || !pay(g, p, pump, "", false)?.ok() {
            break;
        }
        if !ability_window(g, p, Some(h), "+1/+0", Some(5.0), None)? || !live(g, h) {
            break;
        }
        g.perm_mut(h).eot_pt.0 += 1;
        g.bf_ver += 1;
        crate::glog!(g, "    {} pumps Steel Hellkite (+1/+0) for lethal", g.player(p).name);
    }
    Ok(())
}

/// {X}: destroy each nonland permanent with mana value X whose controller was dealt combat damage by this creature
/// this turn. Activate only once each turn.
pub(crate) fn hellkite_go(g: &mut Game, src: PermId, p: PlayerId, x: i64) -> Res<bool> {
    if !live(g, src) || owner(g, src) != p || g.perm(src).data.get(DataKey::Used) == Some(&Val::Stamp(g.turn_stamp())) {
        return Ok(false);
    }
    let hit = hit_players(g, src);
    if hit.is_empty() || !pay(g, p, x as u32, "", false)?.ok() {
        return Ok(false);
    }
    let st = g.turn_stamp();
    g.perm_mut(src).data.set(DataKey::Used, Val::Stamp(st));
    let what = format!("destroy each nonland permanent with mana value {x}");
    ability_run(g, p, Some(src), None, &what, Some(7.0), None, |g| {
        g.batch += 1;
        let prev_batch = g.cur_batch.replace(g.batch);
        let prev = g.destroyer.replace(p);
        g.resolving += 1;
        let doomed: Vec<PermId> =
            all_perms(g).into_iter().filter(|&(q, m)| hit.contains(&q) && mv(g, m) == x as i32).map(|y| y.1).collect();
        let mut r = Ok(());
        for m in doomed {
            if live(g, m) {
                r = r.and(die(g, m, "destroy"));
            }
        }
        g.cur_batch = prev_batch;
        g.destroyer = prev;
        g.resolving -= 1;
        r?;
        if g.resolving == 0 && !g.trig_queue.is_empty() {
            crate::engine::stack::flush_triggers(g)?;
        }
        Ok(())
    })?;
    Ok(true)
}

// ================================================================== Cityscape Leveler
const LEVELER: &str = "Cityscape Leveler";

/// the permanent Leveler destroys: the opposing nonland permanent worth most (3 or more)
fn leveler_target(g: &Game, p: PlayerId) -> Option<PermId> {
    best_opp_nonland(g, p, |x| !indestructible(g, x)).filter(|&t| pval(g, t) >= 3.0)
}

/// destroy it; its controller creates a tapped Powerstone token
fn leveler_destroy(g: &mut Game, p: PlayerId, t: PermId) -> Res {
    let q = g.perm(t).owner;
    crate::engine::removal::apply_removal(g, Some(p), t, "destroy", None)?;
    if !g.perm(t).on_bf && g.player(q).alive {
        make_powerstone(g, q, 1, true)?;
    }
    Ok(())
}

/// When you cast this spell, destroy up to one target nonland permanent. Its controller creates a tapped Powerstone token.
fn leveler_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    if &*g.db.get(c).name != LEVELER {
        return Ok(());
    }
    if crate::human::is_human(g, p) {
        // the person chooses the target (or none: "up to one")
        if let Some(t) = crate::human::triggers_t1::leveler_pick(g, p, "cast")? {
            crate::glog!(g, "    Cityscape Leveler (cast): destroys {}", name_of(g, t));
            leveler_destroy(g, p, t)?;
        }
        return Ok(());
    }
    if let Some(t) = leveler_target(g, p) {
        crate::glog!(g, "    Cityscape Leveler (cast): destroys {}", name_of(g, t));
        leveler_destroy(g, p, t)?;
    }
    Ok(())
}

/// Whenever it attacks, destroy up to one target nonland permanent (the same pick).
fn leveler_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if p != owner(g, src) || !atk.contains(&src) {
        return Ok(vec![]);
    }
    if crate::human::is_human(g, p) {
        // the person chooses the target (or none) once the table has had its say
        if !crate::human::triggers_t1::leveler_cands(g, p).is_empty()
            && trigger_window(g, p, Some(src), "destroy a nonland permanent", Some(6.0))?
            && let Some(t) = crate::human::triggers_t1::leveler_pick(g, p, "attack")?
        {
            crate::glog!(g, "    Cityscape Leveler (attack): destroys {}", name_of(g, t));
            leveler_destroy(g, p, t)?;
        }
        return Ok(vec![]);
    }
    if leveler_target(g, p).is_none() || !trigger_window(g, p, Some(src), "destroy a nonland permanent", Some(6.0))? {
        return Ok(vec![]);
    }
    if let Some(t) = leveler_target(g, p) {
        crate::glog!(g, "    Cityscape Leveler (attack): destroys {}", name_of(g, t));
        leveler_destroy(g, p, t)?;
    }
    Ok(vec![])
}

/// Unearth {8}: from the graveyard at sorcery speed, once per death (it is exiled at the end step)
fn leveler_unearth_opts(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || g.active != Some(p) || !g.player(p).gy.contains(&c) {
        return Ok(vec![]);
    }
    if crate::impls::t6_stax::needle_stops(g, LEVELER) {
        return Ok(vec![]); // Pithing Needle: unearth is an activated ability
    }
    if !can_pay(g, p, 8, "", false) {
        return Ok(vec![]);
    }
    let u = 1.0 + leveler_target(g, p).map_or(0.0, |t| 0.3 * pval(g, t).min(8.0));
    Ok(vec![Opt {
        utility: u,
        label: "unearth Cityscape Leveler".into(),
        act: Some(Action::Use { how: crate::hooks::CardUse::SorceryAbility, f: leveler_unearth, arg: c.0 as i64 }),
    }])
}

fn leveler_unearth(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).gy.contains(&c) || !pay(g, p, 8, "", false)?.ok() {
        return Ok(false);
    }
    ability_run(g, p, None, Some(c), "unearth", None, None, |g| {
        if !g.player(p).gy.contains(&c) {
            return Ok(()); // a copy (a person's Rings of Brighthearth / Camera) found it already returned
        }
        let pl = g.player_mut(p);
        if let Some(i) = pl.gy.iter().position(|&x| x == c) {
            pl.gy.remove(i);
        }
        let m = enter(g, p, c, Enter::default())?;
        g.perm_mut(m).sick = false; // haste
        g.perm_mut(m).data.set(DataKey::Unearth, Val::Bool(true));
        crate::glog!(g, "  {} unearths Cityscape Leveler", g.player(p).name);
        Ok(())
    })?;
    Ok(true)
}

/// the unearthed Leveler is exiled at the beginning of the end step
fn leveler_end(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != owner(g, src) || !g.perm(src).data.truthy(DataKey::Unearth) || !live(g, src) {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "exile it (unearth)", Some(2.0))? || !live(g, src) {
        return Ok(());
    }
    exile_perm(g, src)
}

// ================================================================== Ugin, the Ineffable
const UGIN: &str = "Ugin, the Ineffable";

fn ugin_plus_val(_g: &Game, _p: PlayerId, _src: PermId) -> Option<f64> {
    Some(1.5)
}

/// +1: exile the top card of your library face down and look at it. Create a 2/2 colourless Spirit creature token.
/// When that token leaves the battlefield, put the exiled card into your hand.
pub(crate) fn ugin_plus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let top = g.player_mut(p).library.pop();
    let mut spec = Tokens::new(1, 2);
    spec.tgh = Some(2);
    spec.color = Some(Colors::NONE);
    spec.types = vec!["spirit"];
    let toks = make_tokens(g, p, spec)?;
    let Some(c) = top else { return Ok(()) };
    match toks.first() {
        Some(&tok) => {
            g.player_mut(p).exile.push(c);
            crate::impls::bulk_white::note_card_exiled(g, p); // Ennis's end-step counter counts it
            // the Spirit holds the card: "when that token leaves the battlefield" (`ugin_token_left`, from zones::leave),
            // whether it dies, is exiled or bounced, and whether or not Ugin is still there
            g.perm_mut(tok).data.set(DataKey::Held, Val::List(vec![Val::Player(p), Val::Card(c)]));
            crate::glog!(g, "    Ugin exiles the top card of the library face down; a Spirit token");
        }
        None => g.player_mut(p).hand.push(c), // no token: the "leaves" trigger never happens; the card is not lost
    }
    Ok(())
}

/// zones::leave: token m left the battlefield. A Spirit made by Ugin, the Ineffable puts the card exiled with it into its
/// owner's hand.
pub fn ugin_token_left(g: &mut Game, m: PermId) {
    let Some(Val::List(v)) = g.perm(m).data.get(DataKey::Held).cloned() else { return };
    g.perm_mut(m).data.set(DataKey::Held, Val::None);
    if let [Val::Player(p), Val::Card(c)] = v.as_slice() {
        let pl = g.player_mut(*p);
        if let Some(i) = pl.exile.iter().position(|y| y == c) {
            pl.exile.remove(i);
            pl.hand.push(*c);
            crate::glog!(g, "    Ugin's Spirit leaves: {} returns the exiled card to hand", g.player(*p).name);
        }
    }
}

pub(crate) fn ugin_target(g: &Game, p: PlayerId) -> Option<PermId> {
    best_opp_nonland(g, p, |x| !colors_of(g, x).is_empty() && !indestructible(g, x)).filter(|&t| pval(g, t) >= 3.0)
}

fn ugin_minus_val(g: &Game, p: PlayerId, src: PermId) -> Option<f64> {
    let t = ugin_target(g, p)?;
    if g.perm(src).loyalty.unwrap_or(0) < 3 {
        return None;
    }
    Some(0.8 + 0.3 * pval(g, t).min(8.0))
}

/// −3: destroy target permanent that's one or more colours
fn ugin_minus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    for t in super::common::aimed_perms(g, p, |g| ugin_target(g, p).into_iter().collect()) {
        crate::glog!(g, "    Ugin destroys {}", name_of(g, t));
        crate::engine::removal::apply_removal(g, Some(p), t, "destroy", None)?;
    }
    Ok(())
}

const UGIN_ABS: [WalkerAb; 2] = [
    WalkerAb { delta: 1, label: "exile the top card, a 2/2 Spirit", val: ugin_plus_val, eff: ugin_plus },
    WalkerAb { delta: -3, label: "destroy a coloured permanent", val: ugin_minus_val, eff: ugin_minus },
];

// ================================================================== Quicksilver Amulet
const AMULET: &str = "Quicksilver Amulet";
/// the generic mana of its activation; it is the line between a creature to put in and one to cast
const AMULET_COST: u32 = 4;

/// the generic mana of Amulet `m`'s activation as p pays it: the {4}, less {2} for each Power Artifact on it (`act_cost`)
fn amulet_cost(g: &Game, p: PlayerId, m: PermId) -> u32 {
    crate::impls::t45_urza_yawgmoth::act_cost(g, p, m, AMULET_COST, 0)
}

/// "{4}, {T}: You may put a creature card from your hand onto the battlefield." The effect of the activation: the card
/// leaves p's hand (the hand only: never the command zone, the graveyard or the library) and enters, untapped and
/// summoning sick (`Enter::default`), under p's control. It is not a cast: `was_cast` stays false, so no cast trigger,
/// counterspell, commander tax or "cast from hand" effect sees it, while the enters triggers and the legend rule run as
/// the permanent enters. None when c is not a creature card in p's hand.
pub fn amulet_put(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<PermId>> {
    if !g.db.get(c).creature {
        return Ok(None);
    }
    // the real hand: a card staged in `hand` while it is in exile (impulse draws, Ragavan's, Opposition Agent's) is not in it
    if !in_hand(g, p, c) {
        return Ok(None);
    }
    let i = g.player(p).hand.iter().position(|&x| x == c).unwrap();
    g.player_mut(p).hand.remove(i);
    crate::glog!(g, "    {} puts {} onto the battlefield (Quicksilver Amulet)", g.player(p).name, g.db.get(c).name);
    let m = enter(g, p, c, Enter::default())?;
    check_state(g)?; // the legend rule: a second Karn leaves one of them
    Ok(Some(m))
}

/// is c in p's real hand (`values::hand_proper`: not an exiled card staged in `Player::hand`)
fn in_hand(g: &Game, p: PlayerId, c: CardId) -> bool {
    crate::engine::values::hand_proper(g, p).contains(&c)
}

/// would c's twin make p lose the legend rule: c is legendary and p already controls a permanent of that name
fn amulet_twin(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    d.tag(Tag::Leg)
        && g.player(p).perms.iter().any(|&m| {
            live(g, m)
                && g.perm(m).cd.is_some_and(|x| g.db.get(x).name == d.name)
                && crate::cardcode::is_legendary(g, m)
        })
}

/// what it costs p to cast c now, in mana
fn cast_total(g: &Game, p: PlayerId, c: CardId) -> u32 {
    let cost = crate::engine::mana::cost_of(g, p, c);
    cost.total()
}

/// the creature cards in p's hand the AI would put in: no twin of a legendary one already in play, and a cost above the
/// activation's own `cost` (a creature that costs no more is cast, and the Amulet waits for a bigger one)
fn amulet_wanted(g: &Game, p: PlayerId, cost: u32) -> Vec<CardId> {
    crate::engine::values::hand_proper(g, p)
        .into_iter()
        .filter(|&c| g.db.get(c).creature && !amulet_twin(g, p, c) && cast_total(g, p, c) > cost)
        .collect()
}

/// can p's AI cast c now, at this timing: affordable, allowed (locks) and not one it expects to be countered (Void Mirror
/// with all-colourless mana ...), and, at the end-of-turn window, a flash card (a sorcery-speed creature cannot be cast there)
fn amulet_castable_now(g: &Game, p: PlayerId, c: CardId, at_eot: bool) -> bool {
    let d = g.db.get(c);
    if at_eot && !(d.instant || d.tag(Tag::Flash) || crate::engine::cast::grants_flash(g, p, c)) {
        return false;
    }
    let cost = crate::engine::mana::cost_of(g, p, c);
    crate::engine::mana::can_pay_price(g, p, c, cost.generic(), cost.pips(), false)
        && (!g.cast_checks() || crate::engine::cast::castable(g, p, c, "hand"))
}

/// the creature the AI puts in now, the best of the wanted ones that p cannot cast now (`amulet_castable_now`: not
/// affordable, not allowed, countered as it is cast, or not at sorcery speed at the end-of-turn window): a value like
/// Sneak Attack's (`mine::sneak_worth`: Blightsteel Colossus first while an opponent lives, then the card's worth, its
/// enters value and half its power)
fn amulet_pick(g: &Game, p: PlayerId, at_eot: bool, cost: u32) -> Option<CardId> {
    let stuck: Vec<CardId> =
        amulet_wanted(g, p, cost).into_iter().filter(|&c| !amulet_castable_now(g, p, c, at_eot)).collect();
    max_by(&stuck, |c| super::mine::sneak_worth(g, p, c))
}

/// is p's Amulet `m` ready: on the battlefield, p's, untapped, its abilities on and not locked (Pithing Needle ...)
fn amulet_ready(g: &Game, p: PlayerId, m: PermId) -> bool {
    live(g, m)
        && owner(g, m) == p
        && !g.perm(m).tapped
        && !g.perm(m).neutered
        && !crate::engine::combat::tap_sick(g, m) // an animated Amulet that came this turn cannot pay {T}
        && !crate::cardcode::ability_locked(g, m, p)
}

/// does another card in p's hand want the mana: a nonland card that p can pay for now and its deck's AI would play
/// (`card_utility`), or, at the end-of-turn window, an instant or flash card only (the rest cannot be cast there). The
/// Amulet does not tap p out of a play it has already chosen to make or to hold
fn amulet_competes(g: &Game, p: PlayerId, at_eot: bool) -> bool {
    let s = crate::ai::brain::Situation::new(g, p);
    g.player(p).hand.iter().any(|&c| {
        let d = g.db.get(c);
        if d.land || (at_eot && !(d.instant || d.tag(Tag::Flash))) {
            return false;
        }
        let cost = crate::engine::mana::cost_of(g, p, c);
        crate::engine::mana::can_pay_price(g, p, c, cost.generic(), cost.pips(), d.tag(Tag::Convoke))
            && (!g.cast_checks() || crate::engine::cast::castable(g, p, c, "hand"))
            && crate::ai::brain::card_utility(g, p, &s, c).is_some()
    })
}

/// the AI's use of the Amulet: in its own second main phase, after the plays, and in the end-of-turn window (the end step
/// of the turn before p's, at instant speed), with the {4} otherwise unspent and the best stuck creature in hand
fn amulet_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let at_eot = post.is_none();
    let cost = amulet_cost(g, p, src);
    if !(at_eot || (post == Some(true) && g.active == Some(p)))
        || !amulet_ready(g, p, src)
        || !crate::engine::mana::can_pay_tapping(g, p, &[src], cost, "")
    {
        return Ok(vec![]);
    }
    let Some(c) = amulet_pick(g, p, at_eot, cost) else { return Ok(vec![]) };
    if amulet_competes(g, p, at_eot) {
        return Ok(vec![]);
    }
    let utility = if &*g.db.get(c).name == "Blightsteel Colossus" && g.opps(p).next().is_some() {
        8.0
    } else {
        (2.0 + super::mine::sneak_worth(g, p, c) / 10.0).min(6.0)
    };
    Ok(vec![ability(utility, &format!("Quicksilver Amulet: {}", g.db.get(c).name), src, amulet_go, c.0 as i64)])
}

/// the AI's activation: everything is checked again, {4} is paid, the Amulet taps, and the creature is put in as the
/// ability resolves (the chosen one when it is still in hand, else the best wanted one; none when nothing is left)
fn amulet_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let cost = amulet_cost(g, p, src);
    if !amulet_ready(g, p, src)
        || !can_pay(g, p, cost, "", false)
        || !crate::engine::reserve::pay_tapping(g, p, &[src], cost, "")?
    {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true; // the cost
    ability_run(
        g,
        p,
        Some(src),
        None,
        "put a creature card from your hand onto the battlefield",
        Some(5.0),
        None,
        |g| amulet_resolve_for(g, p, arg, cost),
    )?;
    Ok(true)
}

/// the AI's ability as it resolves: the chosen card (`arg`) when it is still in the real hand and no legend rule loss,
/// else the best wanted creature card there, else nothing
pub fn amulet_resolve(g: &mut Game, p: PlayerId, arg: i64) -> Res {
    amulet_resolve_for(g, p, arg, AMULET_COST)
}

/// `amulet_resolve` for an activation that cost `cost`
fn amulet_resolve_for(g: &mut Game, p: PlayerId, arg: i64, cost: u32) -> Res {
    let c = CardId(arg as u16);
    let pick = if in_hand(g, p, c) && g.db.get(c).creature && !amulet_twin(g, p, c) {
        Some(c)
    } else {
        max_by(&amulet_wanted(g, p, cost), |c| super::mine::sneak_worth(g, p, c))
    };
    if let Some(c) = pick {
        amulet_put(g, p, c)?;
    }
    Ok(())
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, "Nevinyrral's Disk")?;
    c.as_enters = Some(disk_enters);
    c.options = Some(disk_options);
    r.card(db, "Oblivion Stone")?.options = Some(stone_options);
    r.card(db, "Ratchet Bomb")?.options = Some(bomb_options);
    r.card(db, "Darksteel Forge")?.grant_kw = Some(forge_kw);
    let c = r.card(db, LIBERATOR)?;
    c.cast = Some(liberator_cast);
    r.card(db, "Steel Overseer")?.options = Some(overseer_options);
    r.card(db, "Triplicate Titan")?.self_dies = Some(titan_dies);
    r.card(db, "Duplicant")?.etb = Some(duplicant_etb);
    r.card(db, "Kuldotha Forgemaster")?.options = Some(forgemaster_options);
    r.card(db, REPLICATOR)?.cast = Some(replicator_cast);
    let c = r.card(db, "Portal to Phyrexia")?;
    c.etb = Some(portal_etb);
    c.upkeep = Some(portal_upkeep);
    let c = r.card(db, "Spine of Ish Sah")?;
    c.etb = Some(spine_etb);
    c.self_dies = Some(spine_dies);
    r.card(db, "Unstable Obelisk")?.options = Some(obelisk_options);
    let c = r.card(db, HELLKITE)?;
    c.combat_damage = Some(hellkite_hit);
    c.options = Some(hellkite_options);
    let c = r.card(db, LEVELER)?;
    c.self_cast = Some(leveler_cast);
    c.attack = Some(leveler_attack);
    c.end_step = Some(leveler_end);
    r.card(db, "Cityscape Leveler")?.gy_options = Some(leveler_unearth_opts);
    r.card(db, AMULET)?.options = Some(amulet_options);
    walker(r, db, UGIN, &UGIN_ABS)?;
    let c = r.card(db, UGIN)?;
    c.cost = Some(ugin_cost);
    Ok(())
}
