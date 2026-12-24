//! Library-out outlets: Doctor Doom's activated ability and Fblthp's combat-damage trigger.
//! The AI's Fblthp line spans Main1 and combat; its reservation never untaps a source on a planning copy.
use super::combos::{self, Combo, Ready, Step as ComboStep, StepKind};
use crate::ai::{self, t6_table};
use crate::cards::CardDb;
use crate::engine::cast::{cast_card, castable};
use crate::engine::cost::Paid;
use crate::engine::mana::{self, can_pay_spell, cost_of, pay_spell};
use crate::engine::values::{chasm, epow, hand_proper, shielded, stopped};
use crate::engine::{combat, life, repl, stack, zones};
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::line_check::{self as check, Takes};
use crate::state::{Ctx, Game, Step};

const DOOM: &str = "Doctor Doom, Unrivaled";
const FBLTHP: &str = "Fblthp, Impossibly Lost";
const CONSULT: &str = "Demonic Consultation";
const PACT: &str = "Tainted Pact";
const DOOM_ABILITY: &str = "{T}: draw a card and lose 1 life; win if the library is empty";
const PLAN_WORK: u64 = 4_000;

fn named_live(g: &Game, m: PermId, name: &str) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased && !x.neutered && &*x.name == name
}
fn doom_usable(g: &Game, p: PlayerId, m: PermId) -> bool {
    named_live(g, m, DOOM) && !g.perm(m).tapped && !crate::cardcode::ability_locked(g, m, p) && !stopped(g, DOOM)
}
/// A live draw replacement, pending Fblthp trigger, or Doom that can activate now.
pub fn outlet_live(g: &Game, p: PlayerId) -> bool {
    repl::labman(g, p) || g.player(p).lib_win_pending > 0 || doom_ready(g, p).is_some()
}
pub fn doom_ready(g: &Game, p: PlayerId) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| doom_usable(g, p, m) && !combat::tap_sick(g, m))
}
pub fn doom_greavable(g: &Game, p: PlayerId) -> Option<(PermId, PermId)> {
    if g.active != Some(p) || !matches!(g.step, Step::Main1 | Step::Main2) || !g.stack.is_empty() {
        return None;
    }
    let doom = g.player(p).perms.iter().copied().find(|&m| {
        doom_usable(g, p, m)
            && combat::tap_sick(g, m)
            && !crate::engine::values::untargetable_by_its_controller(g, m, crate::cards::Colors::default())
    })?;
    let greaves = g.player(p).perms.iter().copied().find(|&m| {
        named_live(g, m, "Lightning Greaves")
            && !crate::cardcode::ability_locked(g, m, p)
            && !stopped(g, "Lightning Greaves")
    })?;
    Some((doom, greaves))
}
/// The tap is a cost. Removal cannot stop the effect, and state-based losses wait until its win check.
pub fn doom_activate(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(m) = doom_ready(g, p) else { return Ok(false) };
    g.perm_mut(m).tapped = true;
    let imp = if g.player(p).library.len() <= 1 { 9.0 } else { 3.0 };
    stack::ability_run_w(g, p, Some(m), None, DOOM_ABILITY, Some(imp), None, 0.0, |g, _| {
        zones::draw(g, p, 1, false)?;
        life::lose_life(g, p, 1, Some(p), "other", None)?;
        if !g.over && g.player(p).library.is_empty() {
            ai::win(g, p, "Doctor Doom", Some(false))?;
        }
        Ok(())
    })?;
    Ok(true)
}
fn doom_go(g: &mut Game, _src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    doom_activate(g, p)
}
fn doom_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if doom_ready(g, p) != Some(src) {
        return Ok(vec![]);
    }
    let human = crate::human::is_human(g, p);
    let win = g.player(p).library.len() <= 1;
    let next = g.active.and_then(|a| g.after(a).find(|&q| g.player(q).alive));
    let value = post.is_none()
        && next == Some(p)
        && g.player(p).library.len() >= 3
        && g.player(p).life - 1 >= ai::necro_floor(g, p);
    if !human && !win && !value {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: if win { 100.0 } else { 2.5 },
        label: DOOM_ABILITY.into(),
        act: Some(Action::Ability { src, f: doom_go, arg: 0 }),
    }])
}
fn doom_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if g.active == Some(p)
        && g.perm(src).owner == p
        && !crate::human::is_human(g, p)
        && g.player(p).library.len() <= 1
        && doom_ready(g, p) == Some(src)
    {
        doom_activate(g, p)?;
    }
    Ok(())
}

/// The same emptiers serve Doom, a pending Fblthp trigger, and the novel Doomsday piles.
#[derive(Clone, Copy, Debug)]
pub enum Emptier {
    Consult(CardId),
    Pact(CardId),
    Necro(i32),
}
fn necro(g: &Game, p: PlayerId) -> Option<Emptier> {
    let n = i32::try_from(g.player(p).library.len()).ok()?;
    (n > 0 && super::near_death::necro_usable(g, p).is_some() && !g.player(p).life_locked && g.player(p).life > n)
        .then_some(Emptier::Necro(n))
}
// The shared Doomsday helper sees player cast locks only; static locks are can_cast hooks.
fn spell_lock(g: &Game, p: PlayerId) -> bool {
    super::doomsday::silence_up(g, p)
        || g.db.id("Silence").is_some_and(|c| {
            g.opps(p).any(|q| g.player(q).alive)
                && g.opps(p).filter(|&q| g.player(q).alive).all(|q| !crate::engine::cast::cast_allowed(g, q, c, "hand"))
        })
}
fn exile_spells(g: &Game, p: PlayerId, doom: bool) -> Vec<CardId> {
    let pact_first = doom && !spell_lock(g, p);
    let mut cards = super::karn_gilded_selfdeck::exilers(g, p);
    cards.sort_by_key(|&c| (&*g.db.get(c).name == PACT) != pact_first);
    cards
}
/// Preference is provisional: Necropotence, then Pact for unlocked Doom, Consultation otherwise.
pub fn emptier(g: &Game, p: PlayerId, doom: bool) -> Option<Emptier> {
    necro(g, p).or_else(|| {
        exile_spells(g, p, doom).into_iter().find_map(|c| {
            let cost = cost_of(g, p, c);
            can_pay_spell(g, p, c, &cost, false).then_some(if &*g.db.get(c).name == CONSULT {
                Emptier::Consult(c)
            } else {
                Emptier::Pact(c)
            })
        })
    })
}
fn cast_exiler(g: &mut Game, p: PlayerId, c: CardId) -> Res<bool> {
    let old = g.exile_intent.replace((p, c));
    let result = cast_spell(g, p, c, &[]);
    g.exile_intent = old;
    result
}
fn empty(g: &mut Game, p: PlayerId, e: Emptier) -> Res<bool> {
    match e {
        Emptier::Consult(c) | Emptier::Pact(c) => cast_exiler(g, p, c),
        Emptier::Necro(n) => super::near_death::necro_activate(g, p, n, true),
    }
}
fn own_main(g: &Game, p: PlayerId) -> bool {
    g.active == Some(p)
        && matches!(g.step, Step::Main1 | Step::Main2)
        && g.stack.is_empty()
        && !g.over
        && g.player(p).alive
}
fn doom_for_line(g: &Game, p: PlayerId) -> Option<PermId> {
    doom_ready(g, p).or_else(|| doom_greavable(g, p).map(|x| x.0))
}
/// Doctor Doom's "you win the game"
fn doom_takes(g: &Game, p: PlayerId) -> Takes {
    check::outright(g, p)
}

fn doom_exile_ready(g: &Game, p: PlayerId) -> Ready {
    if own_main(g, p)
        && !doom_takes(g, p).is_empty()
        && !g.player(p).library.is_empty()
        && let Some(d) = doom_for_line(g, p)
        && let Some(c) = exile_spells(g, p, true).into_iter().find(|&c| {
            let cost = cost_of(g, p, c);
            can_pay_spell(g, p, c, &cost, false)
        })
    {
        return (true, vec![d], vec![c]);
    }
    (false, vec![], vec![])
}
fn doom_necro_ready(g: &Game, p: PlayerId) -> Ready {
    if own_main(g, p)
        && !doom_takes(g, p).is_empty()
        && necro(g, p).is_some()
        && let Some(d) = doom_for_line(g, p)
    {
        return (true, vec![d], vec![]);
    }
    (false, vec![], vec![])
}
fn greaves_step(g: &mut Game, p: PlayerId) -> Res<bool> {
    if doom_ready(g, p).is_some() {
        return Ok(true);
    }
    let Some((d, e)) = doom_greavable(g, p) else { return Ok(false) };
    super::alela::greaves_go(g, e, p, d.0 as i64)?;
    Ok(doom_ready(g, p).is_some())
}
fn exile_step(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(d) = doom_ready(g, p) else { return Ok(false) };
    // The spell is committed even if this synthetic response removes Doom. Resolution supplies the soft fail.
    combos::interrupted(g, p, &[d])?;
    let Some(c) = exile_spells(g, p, true).into_iter().find(|&c| {
        let cost = cost_of(g, p, c);
        can_pay_spell(g, p, c, &cost, false)
    }) else {
        return Ok(false);
    };
    cast_exiler(g, p, c)?;
    Ok(g.player(p).library.is_empty() && doom_ready(g, p).is_some())
}
fn necro_step(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(e) = necro(g, p) else { return Ok(false) };
    empty(g, p, e)?;
    Ok(g.player(p).library.len() <= 1 && doom_ready(g, p).is_some())
}
fn doom_step(g: &mut Game, p: PlayerId) -> Res<bool> {
    doom_activate(g, p)?;
    Ok(g.over && g.winner == Some(p))
}
fn finish(_g: &mut Game, _p: PlayerId) -> Res {
    Ok(())
}
const fn step(label: &'static str, run: fn(&mut Game, PlayerId) -> Res<bool>) -> ComboStep {
    ComboStep { label, kind: StepKind::Engine, src: combos::no_src, pay: (0, ""), run, keys: combos::no_keys }
}
pub static COMBOS: [Combo; 2] = [
    Combo {
        name: "Doctor Doom + Demonic Consultation / Tainted Pact",
        groups: &[&[DOOM], &[CONSULT, PACT]],
        ready: doom_exile_ready,
        mana: (0, ""),
        finish: Some(finish),
        takes: Some(doom_takes),
        xcost: &[],
        steps: &[
            step("Lightning Greaves onto Doctor Doom", greaves_step),
            step("Demonic Consultation / Tainted Pact exiles the library", exile_step),
            step("tap Doctor Doom", doom_step),
        ],
    },
    Combo {
        name: "Doctor Doom + Necropotence",
        groups: &[combos::QUIET, &[DOOM], &["Necropotence"]],
        ready: doom_necro_ready,
        mana: (0, ""),
        finish: Some(finish),
        takes: Some(doom_takes),
        xcost: &[],
        steps: &[
            step("Lightning Greaves onto Doctor Doom", greaves_step),
            step("pay the library away", necro_step),
            step("tap Doctor Doom", doom_step),
        ],
    },
];

/// Snapshot before a combat damage step: a source dying in that damage still triggers.
pub(crate) fn fblthp_sources(g: &Game, p: PlayerId) -> Vec<PermId> {
    if g.active != Some(p) || g.over || !g.player(p).alive {
        return vec![];
    }
    g.player(p).perms.iter().copied().filter(|&m| named_live(g, m, FBLTHP)).collect()
}

/// A single damage step, also used by callers supplying an already-connected attacker.
pub fn fblthp_damage(g: &mut Game, p: PlayerId, connected: &[PermId]) -> Res {
    let sources = fblthp_sources(g, p);
    fblthp_damage_step(g, p, &sources, connected)
}

/// Resolve the triggers noted in this step, independently of whether their sources survived it.
pub(crate) fn fblthp_damage_step(g: &mut Game, p: PlayerId, sources: &[PermId], connected: &[PermId]) -> Res {
    if !connected.iter().any(|&a| &*g.perm(a).name != "Szadek, Lord of Secrets") {
        return Ok(());
    }
    for &fb in sources {
        if g.over || !g.player(p).alive {
            return Ok(());
        }
        g.player_mut(p).lib_win_pending += 1;
        let r = (|| -> Res<bool> {
            if !crate::human::is_human(g, p)
                && g.player(p).library.len() > 2
                && let Some(e) = emptier(g, p, false)
            {
                empty(g, p, e)?;
            }
            let imp = if g.player(p).library.len() <= 2 { 9.0 } else { 3.0 };
            stack::trigger_window(g, p, Some(fb), "draw two cards; win if your library is empty", Some(imp))
        })();
        g.player_mut(p).lib_win_pending -= 1;
        if !r? {
            continue;
        }
        zones::draw(g, p, 2, false)?;
        if !g.over && g.player(p).library.is_empty() {
            ai::win(g, p, "Fblthp", Some(false))?;
        }
        if g.perm(fb).on_bf && !g.perm(fb).phased {
            let x = g.perm(fb);
            let (owner, card, token) = (x.orig, x.phys.or(x.cd), x.token);
            zones::leave(g, fb)?;
            if !token && let Some(c) = card {
                let mut lib = std::mem::take(&mut g.player_mut(owner).library);
                lib.push(c);
                g.rng.shuffle(&mut lib);
                g.player_mut(owner).library = lib;
            }
        }
    }
    Ok(())
}

/// Attackers and a defender they can hit without blockers or an attack tax. Stable battlefield/seat order.
fn connectors(g: &Game, p: PlayerId) -> Vec<(PermId, PlayerId)> {
    if chasm(g, p) || super::t6_stax::attack_lock(g) {
        return vec![];
    }
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&a| {
            let x = g.perm(a);
            g.is_creature(a)
                && x.on_bf
                && !x.tapped
                && !x.phased
                && (!x.sick || g.player(p).haste_all || combat::has_haste(g, a))
                && (!x.noatk
                    || epow(g, a) >= 3
                    || (!ai::is_main(ai::hand_key(g, p)) && (x.vig || combat::kw(g, a, "vigilance"))))
                && epow(g, a) > 0
                && !crate::dsl::has_kw(g, a, "defender")
                && !super::mine::ring_loot_decks(g, p, a)
                && !crate::cardcode::locked(g, a, "pacify")
        })
        .filter_map(|a| {
            g.opps(p)
                .find(|&q| {
                    g.player(q).alive
                        && !shielded(g, q)
                        && !chasm(g, q)
                        && combat::attack_restrictions(g, p, q).0 == 0
                        && !combat::blockable(g, q, a)
                })
                .map(|q| (a, q))
        })
        .collect()
}
fn fblthp_live(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| named_live(g, m, FBLTHP))
}
pub fn fblthp_armed_now(g: &Game, p: PlayerId) -> bool {
    g.active == Some(p) && g.player(p).fblthp_armed == Some(g.player(p).turns) && fblthp_live(g, p)
}
pub fn fblthp_groups(
    g: &Game,
    p: PlayerId,
    mut groups: Vec<(PlayerId, Vec<PermId>)>,
    pool: &[PermId],
) -> Vec<(PlayerId, Vec<PermId>)> {
    if !fblthp_armed_now(g, p) || g.player(p).combat_no != 1 {
        return groups;
    }
    for (a, q) in connectors(g, p) {
        if !pool.contains(&a) {
            continue;
        }
        for (_, xs) in &mut groups {
            xs.retain(|&m| m != a);
        }
        if let Some((_, xs)) = groups.iter_mut().find(|(d, _)| *d == q) {
            xs.push(a);
        } else {
            groups.push((q, vec![a]));
        }
    }
    groups.retain(|(_, xs)| !xs.is_empty());
    groups
}

/// Hold the coloured sources needed by the second spell out of the first payment (as the self-deck line does).
fn hold_back(g: &Game, p: PlayerId, first: CardId, second: CardId) -> Option<Vec<PermId>> {
    let units = mana::mana_units(g, p, false);
    let cost = cost_of(g, p, second);
    if mana::units_after_cast(g, p, first, &units)
        .is_some_and(|u| mana::plan_pay(g, &u, cost.generic(), cost.pips()).is_some())
    {
        return Some(vec![]);
    }
    // These exile spells have one coloured pip; the other cost is generic, supplied by any remaining source.
    for u in &units {
        let m = match u.src {
            mana::Source::Land(m) | mana::Source::Perm(m) => m,
            _ => continue,
        };
        let rest: Vec<_> = units.iter().filter(|v| v.src != u.src).copied().collect();
        let Some(mut left) = mana::units_after_cast(g, p, first, &rest) else { continue };
        left.extend(units.iter().filter(|v| v.src == u.src).copied());
        if mana::plan_pay(g, &left, cost.generic(), cost.pips()).is_some() {
            return Some(vec![m]);
        }
    }
    None
}
fn cast_spell(g: &mut Game, p: PlayerId, c: CardId, keep: &[PermId]) -> Res<bool> {
    if !hand_proper(g, p).contains(&c) || !castable(g, p, c, "hand") {
        return Ok(false);
    }
    let cost = cost_of(g, p, c);
    for &m in keep {
        g.perm_mut(m).tapped = true;
    }
    let r =
        if can_pay_spell(g, p, c, &cost, false) { pay_spell(g, p, c, &cost, false).map(Paid::ok) } else { Ok(false) };
    for &m in keep {
        g.perm_mut(m).tapped = false;
    }
    if !r? {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx::default()).map(crate::engine::cast::CastOutcome::resolved)
}
fn planning(g: &Game, p: PlayerId) -> Game {
    let mut copy = g.clone();
    copy.log = None;
    copy.audit = None;
    copy.in_search = true;
    copy.plan_for = Some(p);
    copy.board_cap = None;
    copy.work_cap = copy.work + PLAN_WORK;
    copy.cur_cast = None;
    copy.resolving = 0;
    copy.trig_probe = false;
    copy.trig_current = None;
    for pl in &mut copy.players {
        pl.visitor_busy = false;
        pl.visitor_pending = 0;
    }
    let island = copy.db.id("Island").unwrap();
    for q in copy.opps(p).collect::<Vec<_>>() {
        let pl = copy.player_mut(q);
        pl.hand.fill(island);
        pl.library.fill(island);
    }
    copy
}
/// Price a cast without its effect; the actual cast still goes through its own counter window.
fn price_cast(g: &mut Game, p: PlayerId, c: CardId, keep: &[PermId]) -> bool {
    if !castable(g, p, c, "hand") {
        return false;
    }
    let cost = cost_of(g, p, c);
    for &m in keep {
        g.perm_mut(m).tapped = true;
    }
    let paid = can_pay_spell(g, p, c, &cost, false) && pay_spell(g, p, c, &cost, false).is_ok_and(Paid::ok);
    for &m in keep {
        g.perm_mut(m).tapped = false;
    }
    if !paid {
        return false;
    }
    let st = g.turn_stamp();
    let pl = g.player_mut(p);
    if let Some(i) = pl.hand.iter().position(|&x| x == c) {
        pl.hand.remove(i);
    }
    let mut casts = pl.turn_casts.take().filter(|(s, _)| *s == st).map_or(vec![], |(_, cs)| cs);
    casts.push(c);
    pl.turn_casts = Some((st, casts));
    true
}
/// The cast (if needed), its source reservation, and the emptier payable afterwards.
fn arm_plan(g: &Game, p: PlayerId, emptier_needed: bool) -> Option<(Option<CardId>, Vec<PermId>, Option<Emptier>)> {
    let emptier_needed = emptier_needed && !g.player(p).library.is_empty();
    let cast = if fblthp_live(g, p) {
        None
    } else {
        Some(hand_proper(g, p).into_iter().find(|&c| &*g.db.get(c).name == FBLTHP && castable(g, p, c, "hand"))?)
    };
    if let Some(c) = cast {
        let mut candidates = vec![];
        if necro(g, p).is_some() || !emptier_needed {
            candidates.push(vec![]);
        }
        candidates.extend(exile_spells(g, p, false).into_iter().filter_map(|e| hold_back(g, p, c, e)));
        for held in candidates {
            let mut copy = planning(g, p);
            if price_cast(&mut copy, p, c, &held) {
                let e = emptier(&copy, p, false);
                if e.is_some() || !emptier_needed {
                    return Some((cast, held, e));
                }
            }
        }
        None
    } else {
        let e = emptier(g, p, false);
        (e.is_some() || !emptier_needed).then_some((None, vec![], e))
    }
}
pub fn fblthp_armable(g: &Game, p: PlayerId, emptier_needed: bool) -> bool {
    own_main(g, p)
        && g.step == Step::Main1
        && g.player(p).fblthp_armed != Some(g.player(p).turns)
        && !connectors(g, p).is_empty()
        && arm_plan(g, p, emptier_needed).is_some()
        && t6_table::go_risk_covered(g, p, spell_lock(g, p)) <= t6_table::go_threshold(g, p)
}
pub fn arm_fblthp(g: &mut Game, p: PlayerId) -> Res<bool> {
    if !fblthp_armable(g, p, true) {
        return Ok(false);
    }
    if crate::ai::plan_data::protect_before_go(g, p) {
        let reprice = |g: &Game, c: CardId| {
            let mut copy = planning(g, p);
            if !price_cast(&mut copy, p, c, &[]) {
                return None;
            }
            arm_need(&copy, p)
        };
        if let Some(need) = arm_need(g, p) {
            t6_table::protect_before_go_opt_in(g, p, need, &reprice)?;
        }
    }
    if g.over || !g.player(p).alive {
        return Ok(false);
    }
    let Some((cast, keep, _)) = arm_plan(g, p, true) else { return Ok(false) };
    if let Some(c) = cast {
        cast_spell(g, p, c, &keep)?;
    }
    if fblthp_live(g, p) {
        g.player_mut(p).fblthp_armed = Some(g.player(p).turns);
        return Ok(true);
    }
    Ok(false)
}
fn arm_need(g: &Game, p: PlayerId) -> Option<(u32, String)> {
    let (cast, _, e) = arm_plan(g, p, true)?;
    let mut need = cast.map_or((0, String::new()), |c| {
        let cost = cost_of(g, p, c);
        (cost.generic(), cost.pips().to_string())
    });
    if let Some(Emptier::Consult(c) | Emptier::Pact(c)) = e {
        let cost = cost_of(g, p, c);
        need.0 += cost.generic();
        need.1.push_str(cost.pips());
    }
    Some(need)
}
fn arm_go(g: &mut Game, p: PlayerId, _arg: i64) -> Res<bool> {
    arm_fblthp(g, p)
}
fn arm_option(g: &mut Game, p: PlayerId, post: Option<bool>) -> Vec<Opt> {
    if post != Some(false) || crate::human::is_human(g, p) || !fblthp_armable(g, p, true) {
        return vec![];
    }
    vec![Opt { utility: 20.0, label: "Fblthp line".into(), act: Some(Action::Plan { f: arm_go, arg: 0 }) }]
}
fn fblthp_options(g: &mut Game, _src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    Ok(arm_option(g, p, post))
}
fn fblthp_hand(g: &mut Game, _c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if fblthp_live(g, p) {
        return Ok(vec![]);
    }
    Ok(arm_option(g, p, post))
}
/// Dry-run each proposed action on an unopposed, bounded copy, keeping the current taps.
pub fn keep_payable(g: &mut Game, p: PlayerId, cost: (u32, String), opts: Vec<Opt>) -> Vec<Opt> {
    // These callers reserve an exile spell or Teferi's Protection (U2), never an unrelated same-priced creature.
    let reserved = hand_proper(g, p)
        .into_iter()
        .find(|&c| matches!(&*g.db.get(c).name, CONSULT | PACT | "Teferi's Protection") && cost_of(g, p, c) == cost);
    opts.into_iter()
        .filter(|o| {
            let Some(action) = &o.act else { return true };
            let mut copy = planning(g, p);
            crate::ai::act::perform(&mut copy, p, action).is_ok()
                && (copy.winner == Some(p)
                    || (!copy.over
                        && copy.player(p).alive
                        && reserved.map_or_else(
                            || mana::can_pay(&copy, p, cost.0, &cost.1, false),
                            |c| {
                                let cost = cost_of(&copy, p, c);
                                can_pay_spell(&copy, p, c, &cost, false)
                            },
                        )))
        })
        .collect()
}
pub fn filter_opts(g: &mut Game, p: PlayerId, opts: &mut Vec<Opt>) -> Res {
    if !fblthp_armed_now(g, p) {
        return Ok(());
    }
    if let Some(Emptier::Consult(c) | Emptier::Pact(c)) = emptier(g, p, false) {
        let cost = cost_of(g, p, c);
        *opts = keep_payable(g, p, (cost.generic(), cost.pips().to_string()), std::mem::take(opts));
    }
    Ok(())
}
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, DOOM)?;
    c.options = Some(doom_options);
    c.upkeep = Some(doom_upkeep);
    *c = c.at_once(Event::Upkeep);
    let c = r.card(db, FBLTHP)?;
    c.options = Some(fblthp_options);
    c.hand_options = Some(fblthp_hand);
    c.prio = Some(|_, _, _| 0);
    Ok(())
}
