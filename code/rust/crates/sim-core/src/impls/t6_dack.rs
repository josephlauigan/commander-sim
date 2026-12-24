//! Tier 6 batch `dack`: Dack Fayden's white stax pile (rust/agents/archive/t6-batches.md,
//! documents/audit/t6/dack-fayden-white-stax).
//! Cards only: no engine file is touched. What needs the engine is listed in rust/agents/engine-needs-dack.md.
//!
//! - Fiend Hunter, All-Fates Stalker: banishers built on `common::oring_exile` / `oring_return`.
//! - Touch the Spirit Realm: the same, plus Channel (`touch_channel`).
//! - Radiant Solar: venture (Lost Mine of Phandelver only) and its hand ability; Dack marks donated creatures.
//! - Preston, the Vanisher: Illusion token copies of creatures that entered without being cast; the five-Illusion exile.
//! - Dack Fayden, Helping Hand: the flip, shuffle, donation and goad.
//! - Gideon of the Trials: the walker framework (+1 prevent via Dovin's lock, 0 animate, 0 emblem).
//! - Paladin Class: the tax, level-ups, the level 2 anthem (`paladin_pt`) and the level 3 attack trigger.
//!
//!
//! The banishers' enter hooks read "you" from the enter call's `p` (the player the creature entered under), not from
//! the permanent's current controller: Dack puts creatures onto the battlefield under its controller and then
//! donates them, so by the time the queued enter trigger runs the permanent belongs to an opponent but the trigger is
//! still its original controller's (CR 603.3a).

use crate::cards::{CardDb, Colors, Types};
use crate::engine::cast::cast_card;
use crate::engine::choice::{self, Slot, Spec, Tgt, TrigChoice};
use crate::engine::control::{Duration, GoadFor, gain_control, goad};
use crate::engine::life::gain;
use crate::engine::mana::{can_pay, cost_of, pay};
use crate::engine::removal::apply_removal;
use crate::engine::stack::{ability_run, ability_window, target_window, trigger_window};
use crate::engine::values::{epow, once_per_turn, pval, threat, untargetable};
use crate::engine::zones::{Enter, die, discard_cards, enter, enter_token_copy_with, exile_perm, max_by};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::common::{WalkerAb, best_opp_creature, oring_exile, oring_return, oring_take, walker};
use crate::impls::t2::flicker_worth;
use crate::state::{CopyExc, Ctx, DataKey, Game, Val};
use crate::sym::intern;

// ================================================================== Fiend Hunter
/// Full: "you may exile another target creature"; the exiled card returns under its owner's control when Fiend
/// Hunter leaves (a leaves trigger). The AI takes the best opposing creature worth taking (pval >= 1).
fn hunter_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m == src && trigger_window(g, p, Some(src), "exile another target creature", Some(5.0))? && g.perm(src).on_bf {
        oring_exile(g, src, p, |g, x| x != src && g.is_creature(x), false, true)?;
    }
    Ok(())
}

fn hunter_leaves(g: &mut Game, src: Src, _m: PermId) -> Res {
    oring_return(g, src)
}

// ================================================================== All-Fates Stalker
fn pname(g: &Game, p: PlayerId) -> crate::sym::Sym {
    g.player(p).name
}

fn has_sub(g: &Game, m: PermId, s: &str) -> bool {
    crate::engine::chars::has_subtype(g, m, s)
}

/// the ETB: exile up to one target non-Assassin creature until Stalker leaves the battlefield
fn stalker_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m == src && trigger_window(g, p, Some(src), "exile a non-Assassin creature", Some(5.0))? && g.perm(src).on_bf {
        oring_exile(g, src, p, |g, x| !has_sub(g, x, "assassin"), false, true)?;
    }
    Ok(())
}

/// "until this creature leaves": an effect ending, so the card returns at once
fn stalker_leaves(g: &mut Game, src: Src, _m: PermId) -> Res {
    oring_return(g, src)
}

/// Warp {1}{W}: cast from hand for {1}{W}; exile it at the beginning of the next end step (its exiled creature comes
/// back); the card may be cast from exile on a later turn. Not offered to the AI: casting from exile needs an
/// exile-zone options hook the engine lacks (engine-needs-dack.md), so a warped Stalker would be stranded.
const WARP_RECAST_SUPPORTED: bool = false;

fn stalker_hand(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !WARP_RECAST_SUPPORTED || post != Some(false) || !crate::engine::mana::can_pay_cast(g, p, c, 1, "W") {
        return Ok(vec![]);
    }
    // warp pays when the full cost can't be paid this turn
    let cost = cost_of(g, p, c);
    if crate::engine::mana::can_pay_spell(g, p, c, &cost, false) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 2.2,
        label: "All-Fates Stalker (warp)".into(),
        act: Some(Action::Plan { f: stalker_warp, arg: c.0 as i64 }),
    }])
}

fn stalker_warp(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !crate::engine::mana::can_pay_cast(g, p, c, 1, "W") {
        return Ok(false);
    }
    if !crate::engine::mana::pay_cast(g, p, c, 1, "W")?.checked() {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx::default())?.checked();
    let found = g.player(p).perms.iter().copied().find(|&m| g.perm(m).on_bf && g.perm(m).cd == Some(c));
    if let Some(m) = found {
        g.perm_mut(m).data.set(DataKey::Warp, Val::Bool(true));
    }
    Ok(true)
}

/// a warped Stalker is exiled at the beginning of the next end step
fn stalker_end(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    if !g.perm(src).on_bf || !g.perm(src).data.truthy(DataKey::Warp) {
        return Ok(());
    }
    g.perm_mut(src).data.remove(DataKey::Warp);
    crate::glog!(g, "    All-Fates Stalker (warp) is exiled");
    exile_perm(g, src)
}

// ================================================================== Touch the Spirit Realm
fn is_art_or_creature(g: &Game, m: PermId) -> bool {
    g.is_creature(m) || g.perm(m).cd.is_some_and(|c| g.db.get(c).types.has(Types::ARTIFACT))
}

/// Full (both halves): the enchantment's ETB exiles up to one target artifact or creature until it leaves (a person
/// chooses any, their own included, or none; the AI takes the best opposing one); Channel is `touch_channel`.
fn touch_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let cands = |g: &Game| choice::perms_where(g, p, Some(src), &is_art_or_creature);
    let legal =
        |g: &Game, t: Tgt| matches!(t, Tgt::Perm(x) if choice::perm_legal(g, p, Some(src), x, &is_art_or_creature));
    let slot = Slot::up_to(1, "Touch the Spirit Realm: exile which artifact or creature?", &cands, &legal);
    let ai = |g: &Game| {
        let cs: Vec<PermId> = g
            .opps(p)
            .flat_map(|q| g.player(q).perms.clone())
            .filter(|&x| choice::perm_legal(g, p, Some(src), x, &is_art_or_creature))
            .collect();
        max_by(&cs, |x| pval(g, x)).filter(|&x| pval(g, x) >= 1.0).map(TrigChoice::of_perm)
    };
    let name = "exile an artifact or creature";
    let Some(ch) = target_window(g, p, Some(src), name, Some(5.0), &Spec::single(&slot), &ai)? else { return Ok(()) };
    let Some(t) = ch.perm(0) else { return Ok(()) };
    // gone before this resolves: nothing is exiled (CR 610.3b)
    if g.perm(src).on_bf && (g.perm(t).owner == p || crate::engine::ward::pay_ward(g, p, t)?) {
        oring_take(g, src, p, &[t])?;
    }
    Ok(())
}

fn touch_leaves(g: &mut Game, src: Src, _m: PermId) -> Res {
    oring_return(g, src)
}

fn touch_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let best = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| !g.perm(m).phased && !untargetable(g, m) && is_art_or_creature(g, m))
        .map(|m| pval(g, m))
        .fold(0.0, f64::max);
    if best >= 2.0 { 45 + 30.min((6.0 * best) as i32) } else { 0 }
}

/// Channel -- {1}{W}, discard Touch the Spirit Realm: exile target artifact or creature; it returns to the
/// battlefield under its owner's control at the beginning of the next end step (the engine's `eot_returns` list,
/// which Eerie Interlude uses). A token is gone for good. Returns false when it can't be done.
pub fn touch_channel(g: &mut Game, p: PlayerId, c: CardId, target: PermId) -> Res<bool> {
    if !g.player(p).hand.contains(&c) || !can_pay(g, p, 1, "W", false) {
        return Ok(false);
    }
    let legal = move |g: &Game| {
        let x = g.perm(target);
        x.on_bf && !x.phased && is_art_or_creature(g, target) && (x.owner == p || !untargetable(g, target))
    };
    if !legal(g) {
        return Ok(false);
    }
    if !pay(g, p, 1, "W", false)?.checked() {
        return Ok(false);
    }
    discard_cards(g, p, &[c])?;
    crate::glog!(g, "    {} channels Touch the Spirit Realm on {}", g.player(p).name, g.perm(target).name);
    // an activated ability: it goes on the stack, and its target is checked as it resolves
    ability_run(g, p, None, Some(c), "channel: exile until the next end step", None, Some(target), |g| {
        if !legal(g) {
            return Ok(());
        }
        let (cd, orig, tok) = (g.perm(target).phys.or(g.perm(target).cd), g.perm(target).orig, g.perm(target).token);
        apply_removal(g, Some(p), target, "exile", Some(c))?;
        if !tok
            && !g.perm(target).on_bf
            && let Some(cd) = cd
            && !g.player(orig).is_commander(cd)
            && g.player(orig).exile.contains(&cd)
        {
            g.eot_returns.push((orig, cd));
        }
        Ok(())
    })?;
    Ok(true)
}

fn touch_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, m) = (CardId((arg >> 32) as u16), PermId((arg & 0xffff_ffff) as u32));
    touch_channel(g, p, c, m)
}

/// a person's channel: the target is any artifact or creature, chosen as they activate it
fn touch_ask_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let cands = channel_targets(g, p);
    let labels: Vec<String> =
        cands.iter().map(|&m| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(m))).collect();
    let prompt = "Touch the Spirit Realm (channel): exile which artifact or creature until the next end step?";
    let Some(k) = crate::human::choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)? else {
        return Ok(false);
    };
    touch_channel(g, p, c, cands[k])
}

fn channel_targets(g: &Game, p: PlayerId) -> Vec<PermId> {
    choice::all_perms(g).into_iter().filter(|&m| choice::perm_legal(g, p, None, m, &is_art_or_creature)).collect()
}

/// the AI channels it on its own turn to flicker its best enters-the-battlefield creature (it comes back at the end
/// step, summoning sick but untapped), or to clear a good opposing blocker for the turn
fn touch_hand(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || !can_pay(g, p, 1, "W", false) {
        return Ok(vec![]);
    }
    if crate::human::is_human(g, p) {
        if channel_targets(g, p).is_empty() {
            return Ok(vec![]);
        }
        return Ok(vec![Opt {
            utility: 1.0,
            label: "Touch the Spirit Realm (channel)".into(),
            act: Some(Action::Plan { f: touch_ask_go, arg: c.0 as i64 }),
        }]);
    }
    if g.active != Some(p) {
        return Ok(vec![]);
    }
    let arg = |m: PermId| ((c.0 as i64) << 32) | m.0 as i64;
    let mut out = vec![];
    let mine: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && x.owner == p && x.orig == p && !x.token && g.is_creature(m)
        })
        .collect();
    if let Some(m) = max_by(&mine, |m| flicker_worth(g, p, m))
        && flicker_worth(g, p, m) >= 3.0
    {
        out.push(Opt {
            utility: flicker_worth(g, p, m).min(6.0),
            label: format!("Touch the Spirit Realm (channel) on {}", g.perm(m).name),
            act: Some(Action::Plan { f: touch_go, arg: arg(m) }),
        });
    }
    Ok(out)
}

// ================================================================== donation bookkeeping
/// Dack's ETB donates creatures after they entered under its controller, but their queued enter triggers (and the
/// triggers of the other pile creatures that see them) belong to the player who controlled them when they triggered
/// (CR 603.3a). `donated` marks the permanent with (the giver, `enter_no` at the donation); a creature `m` that
/// entered no later than the donation entered while the giver still controlled `src`.
pub fn mark_donated(g: &mut Game, m: PermId, giver: PlayerId) {
    let n = g.enter_no as i64;
    g.perm_mut(m).data.set(DataKey::Flip, Val::List(vec![Val::Player(giver), Val::Int(n)]));
}

/// was `src` under p's control when `m` entered under p? (its controller now, or its controller before Dack gave it
/// away in the same resolution)
pub fn controlled_when(g: &Game, src: PermId, p: PlayerId, m: PermId) -> bool {
    let x = g.perm(src);
    if x.owner == p {
        return true;
    }
    matches!(x.data.get(DataKey::Flip), Some(Val::List(v))
        if matches!((v.first(), v.get(1)), (Some(Val::Player(q)), Some(Val::Int(n)))
            if *q == p && i64::from(g.perm(m).born) <= *n))
}

// ================================================================== Radiant Solar: the dungeon
/// Venture into the dungeon: the engine's dungeon system (`engine::dungeon`) picks the dungeon and branches; for
/// this deck that is Lost Mine of Phandelver, Goblin Lair, Dark Pool (each opponent loses 1, you gain 1).
pub fn venture(g: &mut Game, p: PlayerId) -> Res {
    crate::engine::dungeon::venture(g, p)
}

// ================================================================== Radiant Solar
/// Full: whenever it or another nontoken creature you control enters, venture into the dungeon (including creatures
/// that entered with it under Dack's control before being donated); {W}, discard it: venture and gain 3 life
/// (`solar_hand`, the AI uses it with spare {W} when it can't cast the Angel this turn).
fn solar_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    let counts = m == src || (!g.perm(m).token && g.is_creature(m));
    if counts
        && controlled_when(g, src, p, m)
        && trigger_window(g, p, Some(src), "venture into the dungeon", Some(3.0))?
    {
        venture(g, p)?;
    }
    Ok(())
}

/// {W}, discard Radiant Solar: venture into the dungeon and you gain 3 life
pub fn solar_discard(g: &mut Game, p: PlayerId, c: CardId) -> Res<bool> {
    if !g.player(p).hand.contains(&c) || !can_pay(g, p, 0, "W", false) {
        return Ok(false);
    }
    if !pay(g, p, 0, "W", false)?.checked() {
        return Ok(false);
    }
    discard_cards(g, p, &[c])?;
    venture(g, p)?;
    gain(g, p, 3)?;
    Ok(true)
}

fn solar_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    solar_discard(g, p, CardId(arg as u16))
}

fn solar_hand(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(true) || g.active != Some(p) || !can_pay(g, p, 0, "W", false) {
        return Ok(vec![]);
    }
    // main phase 2 with {W} left over and the Angel not castable: cycle it into a room and 3 life
    let cost = cost_of(g, p, c);
    if can_pay(g, p, cost.generic() + 1, &format!("{}W", cost.pips()), false) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.5,
        label: "Radiant Solar (discard: venture, gain 3)".into(),
        act: Some(Action::Plan { f: solar_go, arg: c.0 as i64 }),
    }])
}

// ================================================================== Preston, the Vanisher
/// the creature type Illusion on a creature of p's (a token copy made by Preston, or any Illusion)
fn illusions(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            g.perm(m).on_bf && !g.perm(m).phased && crate::engine::values::subtypes(g, m).contains(&"illusion")
        })
        .collect()
}

/// Whenever another nontoken creature you control enters, if it wasn't cast, create a token that's a copy of that
/// creature, except it's a 0/1 white Illusion. The copy's own enters trigger fires (it is a copy); Preston doesn't
/// trigger for tokens. Preston counts creatures that entered under its controller in the same resolution it was
/// donated in (`controlled_when`). The copy's exceptions are `CopyExc` (0/1, white, only the Illusion type).
/// Preston copies per turn before the stopgap loop cap stops him (engine-needs-dack.md)
pub const PRESTON_CAP: f64 = 30.0;

fn preston_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    let copy_born = g.player(p).grudge.get(&intern("preston_copy_born")).copied().unwrap_or(0.0);
    if m == src
        || g.perm(m).token
        || f64::from(g.perm(m).born) == copy_born
        || !g.is_creature(m)
        || g.last_cast_etb
        || !controlled_when(g, src, p, m)
    {
        return Ok(());
    }
    let Some(cd) = g.perm(m).cd else { return Ok(()) };
    let label = format!("create a token copy of {}", g.db.get(cd).name);
    if !trigger_window(g, p, Some(src), &label, Some(4.0))? {
        return Ok(());
    }
    // stopgap: an infinite loop (Preston + an uncast Felidar Guardian) would overflow the stack; cap the copies per turn
    let (cap_round, cap_n) = (intern("preston_cap_round"), intern("preston_cap_n"));
    let stamp = (g.round as f64) * 8.0 + g.active.map_or(0.0, |a| a.0 as f64);
    if g.player(p).grudge.get(&cap_round).copied() != Some(stamp) {
        g.player_mut(p).grudge.insert(cap_round, stamp);
        g.player_mut(p).grudge.insert(cap_n, 0.0);
    }
    let n = g.player(p).grudge.get(&cap_n).copied().unwrap_or(0.0);
    if n >= PRESTON_CAP {
        if n == PRESTON_CAP {
            g.player_mut(p).grudge.insert(cap_n, n + 1.0);
            crate::glog!(g, "    Preston loop capped (infinite combo, engine pass will resolve it)");
        }
        return Ok(());
    }
    g.player_mut(p).grudge.insert(cap_n, n + 1.0);
    // the copy is not marked as a token until it has entered: remember its entry number so it never triggers Preston
    let born_key = intern("preston_copy_born");
    let next = g.enter_no as f64 + 1.0;
    g.player_mut(p).grudge.insert(born_key, next);
    // except it's a 0/1 white Illusion with ONLY the Illusion creature type (set as it enters: its own enters trigger
    // sees it)
    let exc = CopyExc {
        pt: Some((0, 1)),
        colors: Some(Colors::from_letters("W")),
        only_subtype: Some("illusion"),
        ..CopyExc::default()
    };
    let made = enter_token_copy_with(g, p, cd, Some(exc));
    g.player_mut(p).grudge.insert(born_key, 0.0);
    if made?.is_some() {
        crate::glog!(g, "    Preston makes a 0/1 Illusion copy of {}", g.db.get(cd).name);
    }
    Ok(())
}

/// {1}{W}, sacrifice five Illusions: exile target nonland permanent
pub fn preston_exile(g: &mut Game, src: PermId, p: PlayerId, target: PermId) -> Res<bool> {
    let tgt_ok = {
        let x = g.perm(target);
        x.on_bf && !x.phased && !untargetable(g, target) && !g.db.get(x.cd.unwrap_or(CardId(0))).land
    };
    let ills = illusions(g, p);
    if !g.perm(src).on_bf || ills.len() < 5 || !tgt_ok || !can_pay(g, p, 1, "W", false) {
        return Ok(false);
    }
    if !pay(g, p, 1, "W", false)?.checked() {
        return Ok(false);
    }
    // sacrifice the least valuable five
    let mut ills = ills;
    ills.sort_by(|&a, &b| pval(g, a).partial_cmp(&pval(g, b)).unwrap_or(std::cmp::Ordering::Equal));
    for &m in ills.iter().take(5) {
        die(g, m, "sac")?;
    }
    crate::glog!(g, "    Preston exiles {}", g.perm(target).name);
    if g.perm(target).on_bf {
        apply_removal(g, Some(p), target, "exile", g.perm(src).cd)?;
    }
    Ok(true)
}

fn preston_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    preston_exile(g, src, p, PermId(arg as u32))
}

fn preston_options(g: &mut Game, src: Src, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || illusions(g, p).len() < 5 || !can_pay(g, p, 1, "W", false) {
        return Ok(vec![]);
    }
    let cands: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| {
            let x = g.perm(m);
            !x.phased && !untargetable(g, m) && x.cd.is_some_and(|c| !g.db.get(c).land)
        })
        .collect();
    let Some(t) = max_by(&cands, |m| pval(g, m)) else { return Ok(vec![]) };
    let v = pval(g, t);
    if v < 3.0 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: v.min(8.0),
        label: format!("Preston: sacrifice five Illusions, exile {}", g.perm(t).name),
        act: Some(Action::Ability { src, f: preston_go, arg: t.0 as i64 }),
    }])
}

// ================================================================== Dack Fayden, Helping Hand
/// When Dack Fayden enters, reveal cards from the top of your library until you reveal X creature cards, where X is
/// the number of opponents you have. Put those creature cards onto the battlefield, then shuffle. They're goaded for
/// the rest of the game. For each of those permanents, choose a different opponent. Each opponent gains control of
/// the permanent for which they were chosen.
///
/// The order follows the rules: every creature enters under Dack's controller (so their enters triggers, Preston's
/// and Radiant Solar's are queued as Dack's controller's), then each is given away (`mark_donated` records the giver
/// for the queued triggers), then the triggers resolve with the opponents' creatures as legal targets. The AI hands
/// the most valuable creature to the least threatening opponent. The goad lasts for the rest of the game (`control::goad`, `GoadFor::Forever`).
fn dack_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m != src || !trigger_window(g, p, Some(src), "reveal creatures and give them away", Some(6.0))? {
        return Ok(());
    }
    flip_and_donate(g, p)?;
    Ok(())
}

/// Dack's ability for p: returns the permanents it put onto the battlefield (now owned by the opponents they went to).
/// Triggers of the entering creatures wait (`g.resolving`, as for a resolving spell) until every creature has been
/// given away, then go on the stack.
pub fn flip_and_donate(g: &mut Game, p: PlayerId) -> Res<Vec<PermId>> {
    g.resolving += 1;
    let r = flip_and_donate_inner(g, p);
    g.resolving -= 1;
    let pile = r?;
    if g.resolving == 0 && !g.trig_queue.is_empty() {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(pile)
}

fn flip_and_donate_inner(g: &mut Game, p: PlayerId) -> Res<Vec<PermId>> {
    let opps: Vec<PlayerId> = g.opps(p).collect();
    let x = opps.len();
    // reveal from the top (the end of the vector) until X creature cards are revealed; the rest stay in the library
    let mut found: Vec<CardId> = vec![];
    let mut i = g.player(p).library.len();
    while i > 0 && found.len() < x {
        i -= 1;
        let c = g.player(p).library[i];
        if g.db.get(c).creature {
            found.push(c);
        }
    }
    for c in &found {
        let lib = &mut g.player_mut(p).library;
        if let Some(i) = lib.iter().position(|x| x == c) {
            lib.remove(i);
        }
    }
    crate::glog!(
        g,
        "    Dack reveals {} creature cards: {}",
        found.len(),
        found.iter().map(|&c| g.db.get(c).name.to_string()).collect::<Vec<_>>().join(", ")
    );
    let flipped = found.clone();
    let mut pile = vec![];
    for c in found {
        pile.push(enter(g, p, c, Enter::default())?);
    }
    crate::engine::tutors::shuffle_only(g, p);
    record_first_flip(g, p, &flipped);
    // the most valuable creature goes to the least threatening opponent; each opponent gets at most one
    let mut order: Vec<PermId> = pile.iter().copied().filter(|&m| g.perm(m).on_bf).collect();
    order.sort_by(|&a, &b| pval(g, b).partial_cmp(&pval(g, a)).unwrap_or(std::cmp::Ordering::Equal));
    let mut who = opps;
    who.sort_by(|&a, &b| threat(g, p, a).partial_cmp(&threat(g, p, b)).unwrap_or(std::cmp::Ordering::Equal));
    let mut given = vec![];
    for (m, q) in order.into_iter().zip(who) {
        mark_donated(g, m, p);
        gain_control(g, q, m, Duration::Permanent);
        goad(g, p, m, GoadFor::Forever);
        given.push(m);
    }
    for &m in &pile {
        // a pile creature that left again (died to a state-based action) has nothing to goad
        if g.perm(m).on_bf && !given.contains(&m) {
            goad(g, p, m, GoadFor::Forever);
        }
    }
    Ok(pile)
}

// ------------------------------------------------------------------ the first flip of the turn, for the combo shortcut
/// the seven creatures of the Dack deck, in the order of the first-flip trace's notation: Abdel, Stalker, Fiend Hunter,
/// Solar, Werefox, Preston, Felidar (`documents/audit/t6/dack-fayden-white-stax/SPEC.md`, "First-flip trace")
pub const SEVEN: [&str; 7] = [
    "Abdel Adrian, Gorion's Ward",
    "All-Fates Stalker",
    "Fiend Hunter",
    "Radiant Solar",
    "Werefox Bodyguard",
    "Preston, the Vanisher",
    "Felidar Guardian",
];

/// grudge keys: the first flip of the turn as `pile bits | (card left in the library + 1) << 7`, and its turn stamp
pub const FLIP_KEY: &str = "dack_first_flip";
pub const FLIP_STAMP_KEY: &str = "dack_first_flip_turn";

fn seven_index(g: &Game, c: CardId) -> Option<usize> {
    let n = &*g.db.get(c).name;
    SEVEN.iter().position(|s| *s == n)
}

/// Records the first Dack flip of this turn when it is exactly three of the seven: which three, and which creature the
/// next flip would leave in the library (the top three creature cards of the shuffled library are the next flip; the
/// fourth is left). Only when the library holds the other four, the case the traces cover. `t6_combos_t6` decides from it.
fn record_first_flip(g: &mut Game, p: PlayerId, found: &[CardId]) {
    let stamp = (g.round as f64) * 8.0 + g.active.map_or(0.0, |a| a.0 as f64);
    let (kf, ks) = (intern(FLIP_KEY), intern(FLIP_STAMP_KEY));
    if g.player(p).grudge.get(&ks).copied() == Some(stamp) || found.len() != 3 {
        return;
    }
    let mut bits = 0u32;
    for &c in found {
        match seven_index(g, c) {
            Some(i) => bits |= 1 << i,
            None => return,
        }
    }
    let creatures: Vec<usize> = g
        .player(p)
        .library
        .iter()
        .rev()
        .filter(|&&c| g.db.get(c).creature)
        .map(|&c| seven_index(g, c).unwrap_or(7))
        .collect();
    // dack-check (2026-10-31): every trace (flips-*.md) has the four creatures outside the pile in the library, where
    // the second flip takes them. With one of them drawn, cast, in the graveyard or exiled, no trace covers the pile
    // (pile 19 without Felidar in the library has no loop at all), so no shortcut: the engine has played the flip, the
    // game goes on and the board combos still see what is really there. Before, such a flip was recorded with "none
    // left" and the table's "wins whatever the second flip is" piles (and, with a flicker spell, 23 and 26-35) won.
    if creatures.len() != 4 || creatures.iter().any(|&i| i >= 7) {
        return;
    }
    let left = creatures[3] as u32 + 1;
    g.player_mut(p).grudge.insert(kf, f64::from(bits | (left << 7)));
    g.player_mut(p).grudge.insert(ks, stamp);
}

// ================================================================== Gideon of the Trials
/// +1: until your next turn, prevent all damage target permanent would deal. Modeled with Dovin's lock
/// (`DataKey::Dovin`, read by combat): the target's combat damage as an attacker is prevented until its next turn.
fn gideon_plus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    if let Some(t) = best_opp_creature(g, p, |_| true) {
        let turns = g.player(p).turns as i64;
        g.perm_mut(t).data.set(DataKey::Dovin, Val::List(vec![Val::Player(p), Val::Int(turns)]));
        crate::glog!(
            g,
            "    Gideon: damage {} would deal is prevented until {}'s next turn",
            g.perm(t).name,
            pname(g, p)
        );
    }
    Ok(())
}

fn gideon_plus_val(g: &Game, p: PlayerId, _src: PermId) -> Option<f64> {
    match best_opp_creature(g, p, |_| true) {
        Some(t) if pval(g, t) >= 3.0 => Some(2.2),
        _ => Some(0.9),
    }
}

/// 0: until end of turn, Gideon becomes a 4/4 Human Soldier creature with indestructible that's still a planeswalker.
/// (The damage-prevention clause is not modeled: indestructible keeps him alive; `gideon_end` undoes it.)
fn gideon_animate(g: &mut Game, _p: PlayerId, src: PermId) -> Res {
    let x = g.perm_mut(src);
    x.data.set(DataKey::Anim, Val::Bool(true));
    x.data.set(DataKey::Indestr, Val::Bool(true));
    x.pow = 4;
    x.tgh = 4;
    for t in ["human", "soldier"] {
        if !x.ttypes.contains(&t) {
            x.ttypes.push(intern(t));
        }
    }
    g.bf_ver += 1;
    crate::glog!(g, "    Gideon becomes a 4/4 indestructible creature until end of turn");
    Ok(())
}

fn gideon_animate_val(g: &Game, p: PlayerId, src: PermId) -> Option<f64> {
    let x = g.perm(src);
    if x.sick || x.data.truthy(DataKey::Anim) || g.opps(p).next().is_none() {
        return None;
    }
    Some(1.6)
}

/// end of turn: Gideon stops being a creature
fn gideon_end(g: &mut Game, src: Src, _p: PlayerId) -> Res {
    if g.perm(src).data.truthy(DataKey::Anim) {
        let x = g.perm_mut(src);
        x.data.remove(DataKey::Anim);
        x.data.remove(DataKey::Indestr);
        x.pow = 0;
        x.tgh = 0;
        x.ttypes.retain(|t| *t != "human" && *t != "soldier");
        g.bf_ver += 1;
    }
    Ok(())
}

/// 0: you get an emblem with "As long as you control a Gideon planeswalker, you can't lose the game and your
/// opponents can't win the game." The emblem is recorded; the lose-the-game check does not read it (engine need).
fn gideon_emblem(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    g.player_mut(p).emblems.push("gideon_trials");
    crate::glog!(g, "    {} gets the Gideon emblem", pname(g, p));
    Ok(())
}

fn gideon_emblem_val(g: &Game, p: PlayerId, _src: PermId) -> Option<f64> {
    (!g.player(p).emblems.contains(&"gideon_trials")).then_some(0.5)
}

const GIDEON: [WalkerAb; 3] = [
    WalkerAb { delta: 1, label: "prevent a permanent's damage", val: gideon_plus_val, eff: gideon_plus },
    WalkerAb { delta: 0, label: "becomes a 4/4 creature", val: gideon_animate_val, eff: gideon_animate },
    WalkerAb { delta: 0, label: "emblem: can't lose", val: gideon_emblem_val, eff: gideon_emblem },
];

// ================================================================== Paladin Class
/// the Class's level (1 until it levels up)
fn paladin_level(g: &Game, src: PermId) -> i64 {
    g.perm(src).data.get(DataKey::Level).map_or(1, Val::int)
}

/// Level 1: spells your opponents cast during your turn cost {1} more to cast.
fn paladin_tax(g: &Game, src: Src, caster: PlayerId, _c: CardId) -> i32 {
    let o = g.perm(src).owner;
    (caster != o && g.active == Some(o) && !g.perm(src).phased) as i32
}

fn creatures_of(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.perm(m).on_bf && g.is_creature(m) && !g.perm(m).phased).count()
}

/// Level 2 ({2}{W}) and Level 3 ({4}{W}), gained one at a time as a sorcery. The AI levels up on its own turn when it
/// has two creatures (Level 3's trigger and Level 2's anthem need a team).
fn paladin_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || g.active != Some(p) || g.perm(src).owner != p || creatures_of(g, p) < 2 {
        return Ok(vec![]);
    }
    let (generic, level) = match paladin_level(g, src) {
        1 => (2, 2),
        2 => (4, 3),
        _ => return Ok(vec![]),
    };
    if !can_pay(g, p, generic, "W", false) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: if level == 3 { 2.5 } else { 1.2 },
        label: format!("Paladin Class level {level}"),
        act: Some(Action::Ability { src, f: paladin_level_up, arg: level }),
    }])
}

fn paladin_level_up(g: &mut Game, src: PermId, p: PlayerId, level: i64) -> Res<bool> {
    let generic = if level == 2 { 2 } else { 4 };
    if !g.perm(src).on_bf
        || g.perm(src).owner != p
        || paladin_level(g, src) != level - 1
        || !can_pay(g, p, generic, "W", false)
    {
        return Ok(false);
    }
    if !pay(g, p, generic, "W", false)?.checked() {
        return Ok(false);
    }
    if ability_window(g, p, Some(src), &format!("level {level}"), None, None)? && g.perm(src).on_bf {
        g.perm_mut(src).data.set(DataKey::Level, Val::Int(level));
        g.selfpt = true; // the Level 2 anthem (paladin_pt)
        crate::glog!(g, "  {} levels Paladin Class to {level}", pname(g, p));
    }
    Ok(true)
}

/// Level 2: creatures you control get +1/+1 (one per Paladin Class of level 2 or more), read from `creature_pt` while
/// `g.selfpt` is on (card-models-3)
fn paladin_pt(g: &Game, m: PermId) -> (i32, i32) {
    if !g.is_creature(m) {
        return (0, 0);
    }
    let o = g.perm(m).owner;
    let n = g
        .player(o)
        .perms
        .iter()
        .filter(|&&y| {
            g.perm(y).on_bf
                && !g.perm(y).phased
                && crate::engine::values::card_name(g, y) == Some("Paladin Class")
                && paladin_level(g, y) >= 2
        })
        .count() as i32;
    (n, n)
}

/// Level 3: whenever you attack, until end of turn target attacking creature gets +1/+1 for each other attacking
/// creature and gains double strike. Once per combat; the AI picks the attacker with the most power.
fn paladin_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if g.perm(src).owner != p || paladin_level(g, src) < 3 || atk.is_empty() {
        return Ok(atk.to_vec());
    }
    let key = intern(&format!("paladin_{}_{}", src.0, g.player(p).combat_no));
    if !once_per_turn(g, p, key) {
        return Ok(atk.to_vec());
    }
    let all: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.perm(m).on_bf && g.perm(m).tapped && atk.contains(&m))
        .collect();
    let all = if all.is_empty() { atk.to_vec() } else { all };
    if let Some(t) = max_by(&all, |m| epow(g, m) as f64)
        && trigger_window(g, p, Some(src), "an attacker gets +1/+1 per other attacker and double strike", Some(4.0))?
        && g.perm(t).on_bf
    {
        let n = all.len() as i32 - 1;
        let x = g.perm_mut(t);
        x.eot_pt = (x.eot_pt.0 + n, x.eot_pt.1 + n);
        if !x.eot_kw.contains(&"double strike") {
            x.eot_kw.push(intern("double strike"));
        }
        crate::glog!(g, "    Paladin Class: {} gets +{n}/+{n} and double strike", g.perm(t).name);
    }
    Ok(atk.to_vec())
}

// ================================================================== registration

// ================================================================== Staff of Compleation
/// "{T}, Pay 1 life: Destroy target permanent you own." The useful targets are the creatures Dack gave away: owned by
/// p, controlled by an opponent. (The parsed ability read "you control" and destroyed p's own permanents; the card
/// override drops it and this option replaces it.)
fn staff_target(g: &Game, p: PlayerId) -> Option<PermId> {
    let theirs: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && !x.token && x.orig == p && x.owner != p && !untargetable(g, m)
        })
        .collect();
    crate::engine::zones::max_by(&theirs, |m| pval(g, m))
}

fn staff_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let s = g.perm(src);
    if post.is_none() || s.tapped || s.owner != p || g.player(p).life <= 5 {
        return Ok(vec![]);
    }
    let Some(t) = staff_target(g, p) else { return Ok(vec![]) };
    let v = pval(g, t);
    if v < 2.0 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: (v / 2.0).min(6.0),
        label: format!("Staff of Compleation: destroy {}", g.perm(t).name),
        act: Some(Action::Ability { src, f: staff_go, arg: 0 }),
    }])
}

fn staff_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    let Some(t) = staff_target(g, p) else { return Ok(false) };
    g.perm_mut(src).tapped = true;
    crate::engine::life::lose_life(g, p, 1, Some(p), intern("pay"), None)?;
    if !ability_window(g, p, Some(src), "Staff of Compleation: destroy", None, Some(t))? {
        return Ok(true);
    }
    if g.perm(t).on_bf {
        apply_removal(g, Some(p), t, "destroy", None)?;
    }
    Ok(true)
}
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, "Staff of Compleation")?.options = Some(staff_options);
    let c = r.card(db, "Fiend Hunter")?;
    c.etb = Some(hunter_etb);
    c.leaves = Some(hunter_leaves);
    let c = r.card(db, "All-Fates Stalker")?;
    c.etb = Some(stalker_etb);
    c.leaves = Some(stalker_leaves);
    crate::impls::partials::at_once(c, crate::hooks::Event::Leaves, true); // an "until" duration, not a trigger
    c.end_step = Some(stalker_end);
    c.hand_options = Some(stalker_hand);
    let c = r.card(db, "Touch the Spirit Realm")?;
    c.etb = Some(touch_etb);
    c.leaves = Some(touch_leaves);
    crate::impls::partials::at_once(c, crate::hooks::Event::Leaves, true);
    c.prio = Some(touch_prio);
    c.hand_options = Some(touch_hand);
    r.card(db, "Dack Fayden, Helping Hand")?.etb = Some(dack_etb);
    let c = r.card(db, "Paladin Class")?;
    c.cost = Some(paladin_tax);
    c.options = Some(paladin_options);
    c.attack = Some(paladin_attack);
    r.creature_pt.push(paladin_pt);
    walker(r, db, "Gideon of the Trials", &GIDEON)?;
    r.card(db, "Gideon of the Trials")?.end_step = Some(gideon_end);
    let c = r.card(db, "Preston, the Vanisher")?;
    c.etb = Some(preston_etb);
    c.options = Some(preston_options);
    let c = r.card(db, "Radiant Solar")?;
    c.etb = Some(solar_etb);
    c.hand_options = Some(solar_hand);
    Ok(())
}

/// test hook: level the Class up to `level` as its controller
#[doc(hidden)]
pub fn paladin_level_up_for_test(g: &mut Game, src: PermId, p: PlayerId, level: i64) -> bool {
    paladin_level_up(g, src, p, level).unwrap_or(false)
}
