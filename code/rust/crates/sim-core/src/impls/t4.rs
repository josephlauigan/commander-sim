//! Python's `cards/impl/t4.py`: the Tier 4 pool decks (Yuriko, Krenko, Chulane, Prosper, Heliod; Grand Arbiter
//! Augustin IV's control staples are kept for the lists that still run them).
//!
//! The counterspells' and other cards' tags (`card(...)`) are in data/cards.json already. Three of t4.py's hooks are
//! replaced in Python by rules2.py's for the same card and event, so they never run and aren't ported: Rionya, Fire
//! Dancer's combat_start, Valakut Exploration's landfall and end_step, and Purphoros, God of the Forge's etb.

use crate::cards::{CardDb, Colors};
use crate::engine::cast::{cast_allowed, cast_card, discard_worst};
use crate::engine::choice::Modes;
use crate::engine::choice::{self, Slot, Spec, Tgt, TrigChoice};
use crate::engine::hooks::hooked;
use crate::engine::life::{gain, lose_life};
use crate::engine::mana::{can_pay, can_pay_spell, pay, pay_spell};
use crate::engine::pool::Kind;
use crate::engine::removal::legal_targets;
use crate::engine::repl;
use crate::engine::stack::{ability_window, target_window, trigger_window};
use crate::engine::tutors::card_worth;
use crate::engine::values::colors_of;
use crate::engine::values::{
    epow, etgh, has_type, once_per_step, once_per_turn, pval, threat, unfired_this_step, untargetable,
};
use crate::engine::zones::{
    Enter, Tokens, bounce, draw, enter, enter_token_copy, leave, make_artifact_tokens, make_tokens, max_by,
};
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt, Registry, Src};
use crate::human::{choices, human_of};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::common::{AURA, AuraSpec, WalkerAb, best_opp_creature, best_opp_nonland, walker};
use crate::satsum::SatSum;
use crate::state::StackItem;
use crate::state::StackKind;
use crate::state::{Ctx, DataKey, Game, TurnStamp, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

// ------------------------------------------------------------------ helpers
/// `m in p.perms`
fn controls(g: &Game, p: PlayerId, m: PermId) -> bool {
    g.perm(m).on_bf && g.perm(m).owner == p
}

fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

/// the card name of a permanent ("" for a token)
fn card_name(g: &Game, m: PermId) -> &str {
    g.perm(m).cd.map_or("", |c| &g.db.get(c).name)
}

fn name(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

fn pname(g: &Game, p: PlayerId) -> &'static str {
    g.player(p).name
}

fn opps(g: &Game, p: PlayerId) -> Vec<PlayerId> {
    g.opps(p).collect()
}

/// p has a permanent with this card name (phased out ones too, as Python's `m.cd.name == x for m in p.perms`)
fn has_named(g: &Game, p: PlayerId, n: &str) -> bool {
    g.player(p).perms.iter().any(|&m| card_name(g, m) == n)
}

/// t1.fresh: once_per_turn(g, p, key) would pass; sets nothing (trigger guards run twice: probe, then real)
fn fresh(g: &Game, p: PlayerId, key: Sym) -> bool {
    g.player(p).flag_turn.get(key) != Some(&g.turn_stamp())
}

/// cardimpl._eot: +dp/+dt until end of turn
fn eot(g: &mut Game, m: PermId, dp: i32, dt: i32) {
    let x = &mut g.perm_mut(m).eot_pt;
    *x = (x.0 + dp, x.1 + dt);
}

/// remove the first copy of c from a zone (Python's `list.remove`)
fn remove_first(v: &mut Vec<CardId>, c: CardId) {
    if let Some(i) = v.iter().position(|&x| x == c) {
        v.remove(i);
    }
}

/// `c.bomb or c.pow`
fn bomb_or_pow(g: &Game, c: CardId) -> i32 {
    let d = g.db.get(c);
    if d.bomb != 0 { d.bomb } else { d.pow }
}

/// a Ninja's worth for the ninjutsu choice: `bomb_or_pow`, or the Tiers 4/5 (yuriko) card's own (Kaito, Sakashima's
/// Student: what it would copy)
fn ninja_worth(g: &Game, p: PlayerId, c: CardId) -> i32 {
    crate::impls::t45_yuriko::ninja_worth(g, p, c).unwrap_or_else(|| bomb_or_pow(g, c))
}

/// the first item with the highest key, for keys that are tuples (Python's `max(xs, key=...)`)
fn first_max<T: Copy, K: PartialOrd>(xs: &[T], key: impl Fn(T) -> K) -> Option<T> {
    let mut best: Option<(T, K)> = None;
    for &x in xs {
        let k = key(x);
        if best.as_ref().is_none_or(|b| k > b.1) {
            best = Some((x, k));
        }
    }
    best.map(|b| b.0)
}

/// the first item with the lowest key, for keys that are tuples (Python's `min(xs, key=...)`)
fn first_min<T: Copy, K: PartialOrd>(xs: &[T], key: impl Fn(T) -> K) -> Option<T> {
    let mut best: Option<(T, K)> = None;
    for &x in xs {
        let k = key(x);
        if best.as_ref().is_none_or(|b| k < b.1) {
            best = Some((x, k));
        }
    }
    best.map(|b| b.0)
}

/// a stable ascending sort by a key (Python's `sorted(xs, key=...)`)
fn sort_by_key<T: Copy, K: PartialOrd>(xs: &mut [T], key: impl Fn(T) -> K) {
    let mut keyed: Vec<(K, T)> = xs.iter().map(|&x| (key(x), x)).collect();
    keyed.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    for (i, (_, x)) in keyed.into_iter().enumerate() {
        xs[i] = x;
    }
}

/// each opponent of p loses n life (a trigger's damage)
fn each_opp_loses(g: &mut Game, p: PlayerId, n: i32) -> Res {
    for q in opps(g, p) {
        lose_life(g, q, n, Some(p), "triggers", None)?;
    }
    Ok(())
}

/// an activated ability of src for the AI's option list
fn ability(utility: f64, label: String, src: PermId, f: crate::hooks::AbilityFn, arg: i64) -> Opt {
    Opt { utility, label, act: Some(Action::Ability { src, f, arg }) }
}

use super::rules2::devotion;
use super::t3::sac_worst_permanent as t3_sac_worst;

/// t3.sac_worst_permanent, result unused
fn sac_worst_permanent(g: &mut Game, p: PlayerId, exclude: Option<PermId>) -> Res {
    t3_sac_worst(g, p, exclude).map(|_| ())
}

// ======================================================== Ninjutsu and Yuriko, the Tiger's Shadow
/// t4.NINJUTSU: each Ninja's ninjutsu cost (generic, pips)
const NINJUTSU: [(&str, u32, &str); 12] = [
    ("Yuriko, the Tiger's Shadow", 0, "UB"),
    ("Ink-Eyes, Servant of Oni", 3, "BB"),
    ("Fallen Shinobi", 2, "UB"),
    ("Higure, the Still Wind", 2, "UU"),
    ("Ingenious Infiltrator", 0, "UB"),
    ("Mist-Syndicate Naga", 2, "U"),
    ("Mistblade Shinobi", 0, "U"),
    ("Moon-Circuit Hacker", 0, "U"),
    ("Prosperous Thief", 1, "U"),
    ("Silent-Blade Oni", 4, "UB"),
    ("Silver-Fur Master", 0, "UB"),
    ("Thousand-Faced Shadow", 2, "UU"),
];

fn ninjutsu_entry(n: &str) -> Option<(u32, &'static str)> {
    // + the Tiers 4/5 (yuriko) Ninjas
    NINJUTSU.iter().chain(crate::impls::t45_yuriko::NINJUTSU.iter()).find(|x| x.0 == n).map(|x| (x.1, x.2))
}

/// `name in NINJUTSU`
pub fn has_ninjutsu(n: &str) -> bool {
    ninjutsu_entry(n).is_some()
}

/// t4.ninjutsu_cost: the card's ninjutsu cost ({2}{U}{B} for one Satoru grants), {1} less per Silver-Fur Master
pub fn ninjutsu_cost(g: &Game, p: PlayerId, n: &str) -> (u32, &'static str) {
    let (gen_, pips) = ninjutsu_entry(n).unwrap_or((2, "UB")); // Satoru grants {2}{U}{B}
    let disc =
        g.player(p).perms.iter().filter(|&&m| card_name(g, m) == "Silver-Fur Master" && !g.perm(m).phased).count();
    (gen_.saturating_sub(disc as u32), pips)
}

/// pool_ai.combat_reserve's costs: the ninjutsu costs of the Ninjas in p's hand
pub fn ninjutsu_costs(g: &Game, p: PlayerId) -> Vec<(u32, String)> {
    g.player(p)
        .hand
        .iter()
        .filter(|&&c| has_ninjutsu(name(g, c)))
        .map(|&c| {
            let (n, pips) = ninjutsu_cost(g, p, name(g, c));
            (n, pips.to_string())
        })
        .collect()
}

/// the ninjutsu p can still use this turn: on its turn before combat damage, with a creature that can attack; its
/// Ninjas in hand, and Yuriko from the command zone
pub fn ninjutsu_ahead(g: &Game, p: PlayerId) -> Vec<(u32, String)> {
    let pl = g.player(p);
    let attacks = || pl.perms.iter().any(|&m| g.is_creature(m) && !g.perm(m).phased && !g.perm(m).sick);
    if g.active != Some(p) || matches!(g.step, crate::state::Step::Main2 | crate::state::Step::End) || !attacks() {
        return vec![];
    }
    let mut out = ninjutsu_costs(g, p);
    if name(g, pl.cmd) == "Yuriko, the Tiger's Shadow" && pl.cmd_in_zone {
        out.push((0, "UB".to_string()));
    }
    out
}

/// t4.ninjutsu: after blockers: return an unblocked attacker to hand and put a Ninja onto the battlefield tapped and
/// attacking (the AI up to three times). A person says which Ninja and which attacker, or none, each time.
pub fn ninjutsu(g: &mut Game, p: PlayerId, atk: &mut Vec<PermId>, _d: PlayerId, assign: &[(PermId, PermId)]) -> Res {
    let person = crate::human::is_human(g, p);
    for _ in 0..if person { 12 } else { 3 } {
        let unbl: Vec<PermId> = atk
            .iter()
            .copied()
            .filter(|&a| {
                !assign.iter().any(|x| x.0 == a)
                    && controls(g, p, a)
                    && (person || !g.perm(a).is_cmd)
                    && g.perm(a).on_bf
            })
            .collect();
        if unbl.is_empty() {
            return Ok(());
        }
        let satoru = g
            .player(p)
            .perms
            .iter()
            .any(|&m| matches!(card_name(g, m), "Satoru Umezawa, Mirror of the Ninja" | "Satoru Umezawa"));
        // (card, is it Yuriko from the command zone)
        let mut cands: Vec<(CardId, bool)> = g
            .player(p)
            .hand
            .iter()
            .filter(|&&c| has_ninjutsu(name(g, c)) || (satoru && g.db.get(c).creature))
            .map(|&c| (c, false))
            .collect();
        let pl = g.player(p);
        if name(g, pl.cmd) == "Yuriko, the Tiger's Shadow" && pl.cmd_in_zone {
            cands.push((pl.cmd, true));
        }
        // (card, from the command zone, its cost): the ones p can pay for
        let mut costed: Vec<(CardId, bool, u32, &'static str)> = vec![];
        for (c, yuri) in cands {
            let n = name(g, c);
            let (mut gen_, mut pips) = ninjutsu_cost(g, p, n);
            if yuri {
                (gen_, pips) = (0, "UB");
            }
            if !has_ninjutsu(n) && satoru {
                (gen_, pips) = (2, "UB");
            }
            let ok = if person {
                crate::human::mana::can_tap_to_pay(g, p, gen_, pips)
            } else {
                can_pay(g, p, gen_, pips, false)
            };
            if ok {
                costed.push((c, yuri, gen_, pips));
            }
        }
        let (c, yuri, gen_, pips, a) = if person {
            let pairs: Vec<(usize, PermId)> =
                (0..costed.len()).flat_map(|i| unbl.iter().map(move |&a| (i, a))).collect();
            if pairs.is_empty() {
                return Ok(());
            }
            let labels: Vec<String> = pairs
                .iter()
                .map(|&(i, a)| format!("{} in, {} back to your hand", name(g, costed[i].0), g.perm(a).name))
                .collect();
            let prompt = "Ninjutsu: which Ninja, for which unblocked attacker?";
            let Some(k) = choices::choose(g, p, "choose", prompt, &labels, Some("no ninjutsu"), None)? else {
                return Ok(());
            };
            let (i, a) = pairs[k];
            let (c, yuri, gen_, pips) = costed[i];
            (c, yuri, gen_, pips, a)
        } else {
            let mut best: Option<(i32, CardId, bool, u32, &'static str)> = None;
            for &(c, yuri, gen_, pips) in &costed {
                let n = name(g, c);
                let v = ninja_worth(g, p, c) + if yuri { 6 } else { 0 } + if has_ninjutsu(n) { 3 } else { 0 };
                if best.is_none_or(|b| v > b.0) {
                    best = Some((v, c, yuri, gen_, pips));
                }
            }
            let Some((_, c, yuri, gen_, pips)) = best else { return Ok(()) };
            let a = first_min(&unbl, |m| (pval(g, m), -epow(g, m))).unwrap();
            if pval(g, a) > (ninja_worth(g, p, c) + 3) as f64 && !yuri {
                return Ok(());
            }
            (c, yuri, gen_, pips, a)
        };
        if person {
            if !crate::human::mana::pay_cost_ask(g, p, gen_, pips, "ninjutsu", None)? {
                return Ok(());
            }
        } else if !pay(g, p, gen_, pips, false)? {
            return Ok(());
        }
        atk.retain(|&x| x != a);
        if g.perm(a).token {
            leave(g, a)?;
        } else {
            bounce(g, a)?;
        }
        if yuri {
            g.player_mut(p).cmd_in_zone = false;
        } else {
            remove_first(&mut g.player_mut(p).hand, c);
        }
        let m = enter(g, p, c, Enter::default())?;
        let x = g.perm_mut(m);
        x.tapped = true;
        x.sick = false;
        if c == g.player(p).cmd {
            g.perm_mut(m).is_cmd = true;
        }
        atk.push(m);
        g.player_mut(p).stat("ninjutsu", 1);
        crate::glog!(g, "    ninjutsu: {} replaces {}", name(g, c), g.perm(a).name);
        if !g.hooks.is_empty() {
            // the attack a ninjutsu trigger can add to (Thousand-Faced Shadow) is passed along
            for (src, imp) in hooked(g, Event::Ninjutsu) {
                (imp.ninjutsu.unwrap())(g, src, p, m, atk)?;
                if g.over {
                    break;
                }
            }
        }
    }
    Ok(())
}

/// every creature card in hand has ninjutsu {2}{U}{B}; ninjutsu digs three deep
fn satoru(g: &mut Game, src: Src, p: PlayerId, _m: PermId, _atk: &mut Vec<PermId>) -> Res {
    if p == owner(g, src) && once_per_turn(g, p, intern(&format!("satoru{}", src.0))) {
        let k = 3.min(g.player(p).library.len());
        let mut top: Vec<CardId> = (0..k).map(|_| g.player_mut(p).library.pop().unwrap()).collect();
        if !top.is_empty() {
            let c = max_by(&top, |c| card_worth(g, p, c, false)).unwrap();
            remove_first(&mut top, c);
            g.player_mut(p).hand.push(c);
        }
        g.player_mut(p).library.splice(0..0, top);
    }
    Ok(())
}

/// t4._ninja: a Ninja (Changeling Outcast too)
pub fn ninja(g: &Game, m: PermId) -> bool {
    has_type(g, m, "ninja")
}

/// commander ninjutsu; each Ninja hit reveals the top card: to hand, each opponent loses its mana value
fn yuriko(g: &mut Game, src: Src, p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    let o = owner(g, src);
    if owner(g, a) != o || !ninja(g, a) || g.player(p).library.is_empty() {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "reveal the top card, each opponent loses its mana value", Some(5.0))? {
        return Ok(());
    }
    let Some(c) = g.player_mut(p).library.pop() else { return Ok(()) };
    let pl = g.player_mut(p);
    pl.hand.push(c);
    pl.seen.insert(c);
    let cmc = g.db.get(c).cmc as i32;
    if cmc != 0 {
        for q in opps(g, p) {
            lose_life(g, q, cmc, Some(p), "triggers", Some(false))?; // life loss, not damage
        }
    }
    crate::glog!(g, "    Yuriko reveals {}: each opponent loses {}", name(g, c), cmc);
    Ok(())
}

/// ninjutsu {0}{U}{B}: a Ninja you control deals combat damage: draw a card
fn infiltrator(g: &mut Game, src: Src, _p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    let o = owner(g, src);
    if owner(g, a) == o && ninja(g, a) && trigger_window(g, o, Some(src), "draw a card", None)? {
        draw(g, o, 1, false)?;
    }
    Ok(())
}

/// ninjutsu {U}: returns the best creature of the damaged player's to hand
fn mistblade(g: &mut Game, src: Src, _p: PlayerId, a: PermId, d: PlayerId, _dmg: i32) -> Res {
    if a != src {
        return Ok(());
    }
    let cs: Vec<PermId> =
        g.player(d).perms.iter().copied().filter(|&m| g.is_creature(m) && !untargetable(g, m)).collect();
    let Some(t) = max_by(&cs, |m| pval(g, m)) else { return Ok(()) };
    let o = owner(g, src);
    if trigger_window(g, o, Some(src), &format!("return {} to hand", g.perm(t).name), Some(5.0))? && controls(g, d, t) {
        bounce(g, t)?;
    }
    Ok(())
}

/// ninjutsu {U}: draws on combat damage
fn hacker(g: &mut Game, src: Src, p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if a == src && trigger_window(g, p, Some(src), "draw a card", None)? {
        draw(g, p, 1, false)?;
    }
    Ok(())
}

/// ninjutsu {1}{U}: a Treasure once per damaged player each damage step, when a Ninja or Rogue of yours connects
fn thief(g: &mut Game, src: Src, p: PlayerId, a: PermId, d: PlayerId, _dmg: i32) -> Res {
    let k = intern(&format!("thief{}_{}", src.0, d.0));
    if owner(g, a) == owner(g, src)
        && (ninja(g, a) || has_type(g, a, "rogue"))
        && unfired_this_step(g, p, k)
        && trigger_window(g, p, Some(src), "create a Treasure", None)?
        && once_per_step(g, p, k)
    {
        make_artifact_tokens(g, p, "Treasure", 1)?;
    }
    Ok(())
}

/// ninjutsu {2}{U}: a token copy of itself on combat damage
fn naga(g: &mut Game, src: Src, p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if a == src && trigger_window(g, p, Some(src), "create a token copy", None)? {
        let cd = g.perm(src).cd.unwrap();
        enter_token_copy(g, p, cd)?;
    }
    Ok(())
}

/// ninjutsu {3}{B}{B}: reanimates the damaged player's best creature card under your control
fn inkeyes(g: &mut Game, src: Src, p: PlayerId, a: PermId, d: PlayerId, _dmg: i32) -> Res {
    if a != src {
        return Ok(());
    }
    let creatures =
        |g: &Game| -> Vec<CardId> { g.player(d).gy.iter().copied().filter(|&c| g.db.get(c).creature).collect() };
    if creatures(g).is_empty() || !trigger_window(g, p, Some(src), "reanimate a creature card", Some(5.0))? {
        return Ok(());
    }
    let cs = creatures(g);
    let Some(c) = first_max(&cs, |c| bomb_or_pow(g, c)) else { return Ok(()) };
    remove_first(&mut g.player_mut(d).gy, c);
    enter(g, p, c, Enter { orig: Some(d), ..Enter::default() })?;
    Ok(())
}

/// ninjutsu {2}{U}{B}: exiles the top two cards of the damaged player's library and plays them free. (A permanent
/// card stays in their exile as it enters under your control, as in the Python.)
fn shinobi(g: &mut Game, src: Src, p: PlayerId, a: PermId, d: PlayerId, _dmg: i32) -> Res {
    if a != src || g.player(d).library.is_empty() {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "exile the top two cards, play them free", Some(5.0))? {
        return Ok(());
    }
    for _ in 0..2 {
        let Some(c) = g.player_mut(d).library.pop() else { return Ok(()) };
        g.player_mut(d).exile.push(c);
        let def = g.db.get(c);
        if def.land {
            continue;
        }
        if def.perm {
            enter(g, p, c, Enter { was_cast: true, orig: Some(d), ..Enter::default() })?;
        } else if (def.instant || def.sorcery)
            && let Some(ctx) = crate::impls::vivi_cards::effect_ctx(g, p, c, Some(d))?
        {
            // back to d's graveyard (`ctx.owner`); not cast, it stays exiled
            let _ = crate::engine::cast::cast_held(g, p, c, "hand", "exile", ctx, |h| {
                h.player_mut(d).exile.take(c);
                h.player_mut(p).hand.push(c);
                Ok(true)
            })?;
        }
    }
    Ok(())
}

/// ninjutsu {4}{U}{B}: casts the best card from the damaged player's hand free
fn oni(g: &mut Game, src: Src, p: PlayerId, a: PermId, d: PlayerId, _dmg: i32) -> Res {
    if a != src {
        return Ok(());
    }
    let cards = |g: &Game| -> Vec<CardId> {
        g.player(d).hand.iter().copied().filter(|&c| !g.db.get(c).land && !g.db.get(c).tag(Tag::Ctr)).collect()
    };
    if cards(g).is_empty() || !trigger_window(g, p, Some(src), "cast a card from that player's hand", Some(5.0))? {
        return Ok(());
    }
    let cs = cards(g);
    let Some(c) = max_by(&cs, |c| card_worth(g, d, c, false)) else { return Ok(()) };
    if g.db.get(c).perm {
        remove_first(&mut g.player_mut(d).hand, c);
        enter(g, p, c, Enter { was_cast: true, orig: Some(d), ..Enter::default() })?;
    } else if let Some(ctx) = crate::impls::vivi_cards::effect_ctx(g, p, c, Some(d))? {
        // back to d's graveyard (`ctx.owner`); not cast, it stays in d's hand
        let _ = crate::engine::cast::cast_held(g, p, c, "hand", "their_hand", ctx, |h| {
            remove_first(&mut h.player_mut(d).hand, c);
            h.player_mut(p).hand.push(c);
            Ok(true)
        })?;
    }
    Ok(())
}

/// ninjutsu {2}{U}{U}: searches for a Ninja on combat damage
fn higure(g: &mut Game, src: Src, p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if a == src && trigger_window(g, p, Some(src), "search for a Ninja", None)? {
        crate::impls::t1::tutor_named(
            g,
            p,
            &|g, c| g.db.get(c).has_subtype("ninja"),
            1,
            "hand",
            "Higure, the Still Wind",
        )?;
    }
    Ok(())
}

/// it entered from hand attacking (ninjutsu): a token copy of another attacking creature, tapped and attacking.
/// Only the ninjutsu itself triggers it, so a token copy (or a Shadow tapped by Thalia, Heretic Cathar) never does.
fn thousand_faced(g: &mut Game, src: Src, _p: PlayerId, m: PermId, atk: &mut Vec<PermId>) -> Res {
    if m != src {
        return Ok(());
    }
    let others: Vec<PermId> =
        atk.iter().copied().filter(|&x| x != src && g.perm(x).cd.is_some() && controls(g, owner(g, x), x)).collect();
    if let Some(b) = max_by(&others, |x| pval(g, x)) {
        if let Some(t) = crate::engine::zones::enter_copy_of(g, owner(g, src), b, None)? {
            let x = g.perm_mut(t);
            x.tapped = true;
            x.sick = false;
            atk.push(t);
        }
    }
    Ok(())
}

/// Tetsuko Umezawa: your creatures with power or toughness 1 or less can't be blocked
fn tetsuko(g: &Game, src: Src, m: PermId, kw: Sym) -> bool {
    kw == "unblockable" && owner(g, m) == owner(g, src) && g.is_creature(m) && (epow(g, m) <= 1 || etgh(g, m) <= 1)
}

fn always_2_5(_: &Game, _: PlayerId, _: PermId) -> Option<f64> {
    Some(2.5)
}

fn always_3(_: &Game, _: PlayerId, _: PermId) -> Option<f64> {
    Some(3.0)
}

fn always_2(_: &Game, _: PlayerId, _: PermId) -> Option<f64> {
    Some(2.0)
}

fn always_1(_: &Game, _: PlayerId, _: PermId) -> Option<f64> {
    Some(1.0)
}

fn draw1(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    draw(g, p, 1, false)
}

/// t4._kaito_minus: an unblockable 1/1 Ninja
fn kaito_minus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let spec = Tokens { color: Some(Colors::from_letters("U")), types: vec!["ninja"], ..Tokens::new(1, 1) };
    for t in make_tokens(g, p, spec)? {
        g.perm_mut(t).data.set(DataKey::Unblockable, Val::Bool(true));
    }
    Ok(())
}

fn always_8(_: &Game, _: PlayerId, _: PermId) -> Option<f64> {
    Some(8.0)
}

fn always_9(_: &Game, _: PlayerId, _: PermId) -> Option<f64> {
    Some(9.0)
}

/// rules.give_emblem: p gets an emblem (its effects: rules.emblem_cast, emblem_combat ...)
fn give_emblem(g: &mut Game, p: PlayerId, kind: Sym) {
    let e = &mut g.player_mut(p).emblems;
    if !e.contains(&kind) {
        e.push(kind);
    }
}

/// rules.ult's -7 for Kaito: the emblem (combat damage puts a creature from your library onto the battlefield)
fn kaito_ult(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    give_emblem(g, p, "kaito");
    Ok(())
}

/// Kaito Shizuki (Approximate: phasing on its first turn is not modeled; the Ninja token is unblockable). The -7 is
/// rules.py's (`rules.ult` appends it to t4's list); the whole list is registered here.
static KAITO: [WalkerAb; 3] = [
    WalkerAb { delta: 1, label: "draw (discard unless attacked)", val: always_2_5, eff: draw1 },
    WalkerAb { delta: -2, label: "unblockable Ninja", val: always_3, eff: kaito_minus },
    WalkerAb { delta: -7, label: "emblem", val: always_8, eff: kaito_ult },
];

// ======================================================== Krenko, Mob Boss (Goblins)
/// t4.goblins: n 1/1 red Goblins
pub fn goblins(g: &mut Game, p: PlayerId, n: u32) -> Res<Vec<PermId>> {
    let spec = Tokens { color: Some(Colors::from_letters("R")), types: vec!["goblin"], ..Tokens::new(n, 1) };
    make_tokens(g, p, spec)
}

/// t4._goblin_haste: Goblin Warchief or Goblin Chieftain gives p's Goblins haste
fn goblin_haste(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| matches!(card_name(g, m), "Goblin Warchief" | "Goblin Chieftain"))
}

/// {T}: a Goblin per Goblin (instant speed). Without a haste enabler the tokens can't attack the turn they're made,
/// so Krenko waits for the end of the turn before yours (the tokens are ready to attack, and sorcery-speed removal
/// and wipes had their chance); with haste, activating in your main phase attacks right away.
pub(crate) fn krenko(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    // (Tiers 4/5 krenko: Thousand-Year Elixir, "as though those creatures had haste")
    let elixir = super::t45_krenko::elixir(g, p);
    if x.tapped || (x.sick && !crate::dsl::has_kw(g, src, "haste") && !goblin_haste(g, p) && !elixir) {
        return Ok(vec![]);
    }
    let n = crate::impls::t1::count_type(g, p, "goblin", false) as f64;
    let haste = goblin_haste(g, p) || has_named(g, p, "Legion Loyalist");
    let u = match post {
        None => 3.5 + 0.4 * n, // end of the turn before yours
        Some(false) => {
            if haste {
                3.0 + 0.4 * n
            } else if n < 4.0 {
                0.2
            } else {
                1.0 + 0.2 * n
            }
        }
        Some(true) => 0.2 + 0.1 * n, // after combat: only if nothing better will come
    };
    Ok(vec![ability(u, format!("Krenko: {n} Goblins"), src, krenko_go, 0)])
}

fn krenko_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if g.perm(src).tapped {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    if !ability_window(g, p, Some(src), "a Goblin per Goblin", Some(5.0), None)? {
        return Ok(true);
    }
    let n = crate::impls::t1::count_type(g, p, "goblin", false);
    goblins(g, p, n.max(0) as u32)?;
    crate::glog!(g, "  Krenko makes {} Goblins", n);
    Ok(true)
}

/// Goblin Warchief: Goblins you control have haste
fn warchief_haste(g: &Game, src: Src, m: PermId, kw: Sym) -> bool {
    kw == "haste" && owner(g, m) == owner(g, src) && has_type(g, m, "goblin")
}

/// Goblin Chieftain: other Goblins you control have haste
fn chieftain_haste(g: &Game, src: Src, m: PermId, kw: Sym) -> bool {
    kw == "haste" && owner(g, m) == owner(g, src) && has_type(g, m, "goblin") && m != src
}

/// common._reducer for Goblin Warchief: Goblin spells cost {1} less
fn warchief_cost(g: &Game, src: Src, caster: PlayerId, c: CardId) -> i32 {
    if caster == owner(g, src) && g.db.get(c).has_subtype("goblin") { -1 } else { 0 }
}

/// t4._etb_goblins: n Goblins as it enters
fn etb_goblins(g: &mut Game, src: Src, m: PermId, n: u32) -> Res {
    let o = owner(g, src);
    let text = format!("create {n} Goblin{}", if n > 1 { "s" } else { "" });
    if m == src && trigger_window(g, o, Some(src), &text, None)? {
        goblins(g, o, n)?;
    }
    Ok(())
}

/// Beetleback Chief: two Goblins
fn beetleback(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    etb_goblins(g, src, m, 2)
}

/// Siege-Gang Commander (Approximate: three Goblins; the sacrifice-for-2 ability works as a sacrifice outlet)
fn siege_gang(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    etb_goblins(g, src, m, 3)
}

/// Goblin Instigator: one Goblin
fn instigator(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    etb_goblins(g, src, m, 1)
}

/// Mogg War Marshal (Approximate: Goblin on entry and death; echo not paid)
fn mogg(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if m == src && trigger_window(g, o, Some(src), "create a Goblin", None)? {
        goblins(g, o, 1)?;
    }
    Ok(())
}

fn mogg_dies(g: &mut Game, _src: Src, m: PermId, _cause: Sym) -> Res {
    let o = owner(g, m);
    if trigger_window(g, o, Some(m), "create a Goblin", None)? {
        goblins(g, o, 1)?;
    }
    Ok(())
}

/// Hordeling Outburst: three Goblins
fn outburst(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    goblins(g, p, 3)?;
    Ok("gy")
}

fn prio_55(_: &Game, _: PlayerId, _: CardId) -> i32 {
    55
}

fn prio_45(_: &Game, _: PlayerId, _: CardId) -> i32 {
    45
}

fn prio_0(_: &Game, _: PlayerId, _: CardId) -> i32 {
    0
}

/// Impact Tremors: 1 damage to each opponent per creature of yours entering
fn tremors(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if owner(g, m) == o
        && g.is_creature(m)
        && m != src
        && trigger_window(g, o, Some(src), "1 damage to each opponent", None)?
    {
        each_opp_loses(g, o, 1)?;
    }
    Ok(())
}

/// Pashalik Mons (Partial: a Goblin dying deals 1; the token-making activation is not used)
fn mons(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    let o = owner(g, src);
    if owner(g, m) == o
        && (m == src || has_type(g, m, "goblin"))
        && trigger_window(g, o, Some(src), "1 damage to any target", None)?
    {
        super::t2::best_target_any_by(g, o, 1, Some(src))?;
    }
    Ok(())
}

/// Goblin Sharpshooter (Approximate: 1 damage whenever a creature dies; the untap loop is abstracted)
fn sharpshooter(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    let o = owner(g, src);
    if m != src && trigger_window(g, o, Some(src), "1 damage to any target", None)? {
        super::t2::best_target_any_by(g, o, 1, Some(src))?;
    }
    Ok(())
}

/// Goblin Chainwhirler: 1 damage to each opponent and each creature they control
fn chainwhirler(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if m == src && trigger_window(g, o, Some(src), "1 damage to each opponent and their creatures", Some(5.0))? {
        let ll = crate::engine::life::has_lifelink(g, src);
        let mut dealt = 0;
        // one event: each opponent and each creature and planeswalker they control
        crate::engine::removal::at_once(g, |g| {
            let (mut hits, mut walkers) = (vec![], vec![]);
            for q in opps(g, o) {
                let prev = g.damage_src.replace(src);
                dealt += crate::engine::life::lose_life_dealt(g, q, 1, Some(o), "triggers", None)?;
                g.damage_src = prev;
                for &x in &g.player(q).perms {
                    if crate::engine::damage::is_walker(g, x) {
                        walkers.push(x);
                    } else {
                        hits.push((x, 1));
                    }
                }
            }
            for w in walkers {
                dealt += crate::engine::damage::walker_hit(g, o, Some(src), w, 1, None)?;
            }
            dealt += crate::engine::life::damage_creatures(g, o, Some(src), &hits)?;
            Ok(())
        })?;
        crate::engine::life::lifelink(g, src, ll, dealt)?;
    }
    Ok(())
}

/// Goblin Lackey: combat damage puts a Goblin from hand onto the battlefield
fn lackey(g: &mut Game, src: Src, p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if a != src {
        return Ok(());
    }
    let gobs = |g: &Game| -> Vec<CardId> {
        g.player(p).hand.iter().copied().filter(|&c| g.db.get(c).has_subtype("goblin") && g.db.get(c).perm).collect()
    };
    if gobs(g).is_empty() || !trigger_window(g, p, Some(src), "put a Goblin onto the battlefield", None)? {
        return Ok(());
    }
    let gs = gobs(g);
    if let Some(c) = max_by(&gs, |c| g.db.get(c).cmc as f64) {
        remove_first(&mut g.player_mut(p).hand, c);
        enter(g, p, c, Enter::default())?;
    }
    Ok(())
}

/// Goblin Recruiter (Approximate: stacks the four best Goblins on top)
fn recruiter(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if !trigger_window(g, o, Some(src), "stack Goblins on top", None)? {
        return Ok(());
    }
    let mut gs: Vec<CardId> =
        crate::engine::zones::searchable(g, o).into_iter().filter(|&c| g.db.get(c).has_subtype("goblin")).collect();
    sort_by_key(&mut gs, |c| card_worth(g, o, c, false));
    let mut gs: Vec<CardId> = gs[gs.len().saturating_sub(4)..].to_vec();
    gs.retain(|&c| crate::engine::zones::take_found(g, o, c));
    crate::engine::tutors::shuffle_library(g, o);
    g.player_mut(o).library.extend(gs);
    Ok(())
}

/// Goblin Ringleader: the Goblins from the top four to hand
fn ringleader(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if m == src && trigger_window(g, o, Some(src), "take the Goblins from the top four", None)? {
        crate::impls::t1::look_take(g, o, 4, &|g, c| g.db.get(c).has_subtype("goblin"), "hand", 4)?;
    }
    Ok(())
}

/// Muxus, Goblin Grandee (Partial: Goblins from the top six onto the battlefield; the attack pump is not used)
fn muxus(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if !trigger_window(g, o, Some(src), "Goblins from the top six onto the battlefield", Some(6.0))? {
        return Ok(());
    }
    let k = 6.min(g.player(o).library.len());
    let top: Vec<CardId> = (0..k).map(|_| g.player_mut(o).library.pop().unwrap()).collect();
    for c in top {
        let d = g.db.get(c);
        if d.creature && d.has_subtype("goblin") && d.cmc <= 5 {
            enter(g, o, c, Enter::default())?;
        } else {
            g.player_mut(o).library.insert(0, c);
        }
    }
    Ok(())
}

/// Goblin Piledriver: +2/+0 per other attacking Goblin
fn piledriver(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if atk.contains(&src) && trigger_window(g, p, Some(src), "gets +2/+0 per other attacking Goblin", None)? {
        let n = atk.iter().filter(|&&m| m != src && has_type(g, m, "goblin")).count() as i32;
        eot(g, src, 2 * n, 0);
    }
    Ok(vec![])
}

/// Battle Cry Goblin (Approximate: pack tactics Goblin; the pump is not used)
fn battle_cry(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if atk.contains(&src)
        && atk.iter().map(|&m| epow(g, m)).ssum() >= 6
        && trigger_window(g, p, Some(src), "create an attacking Goblin", None)?
    {
        let spec = Tokens {
            color: Some(Colors::from_letters("R")),
            types: vec!["goblin"],
            attacking: true,
            sick: false,
            ..Tokens::new(1, 1)
        };
        return make_tokens(g, p, spec);
    }
    Ok(vec![])
}

/// Krenko, Tin Street Kingpin: a +1/+1 counter, then Goblins equal to its power
fn kingpin(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if atk.contains(&src) && trigger_window(g, p, Some(src), "a +1/+1 counter, then Goblins equal to its power", None)?
    {
        repl::put_plus(g, src, 1);
        let n = epow(g, src);
        goblins(g, p, n.max(0) as u32)?;
    }
    Ok(vec![])
}

/// Battle Hymn (Approximate: adds R per creature; used only with a big hand)
fn hymn(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let n = g.player(p).perms.iter().filter(|&&m| g.is_creature(m)).count() as u32;
    g.player_mut(p).mana.add(Kind::R, n); // {R} for each creature: red mana
    Ok("gy")
}

/// Thornbite Staff (Approximate: attaches to Krenko; the untap loop is a combo)
fn staff(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        let o = owner(g, src);
        let k = g.player(o).perms.iter().copied().find(|&x| card_name(g, x) == "Krenko, Mob Boss");
        if k.is_some() {
            g.perm_mut(src).attached = k;
        }
    }
    Ok(())
}

/// t4._chandra_plus: exile the top card: cast it, or 2 damage to each opponent
fn chandra_plus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let Some(c) = g.player_mut(p).library.pop() else { return Ok(()) };
    let d = g.db.get(c);
    let (gen_, pips) = (d.generic, d.pips.to_string());
    if !d.land
        && can_pay_spell(g, p, c, gen_, &pips, false)
        && !d.tag(Tag::Ctr)
        && let Some(ctx) = crate::impls::vivi_cards::effect_ctx(g, p, c, None)?
        && crate::engine::cast::cast_held(g, p, c, "hand", "exile", ctx, |h| {
            let paid = pay_spell(h, p, c, gen_, &pips, false)?;
            if paid {
                h.player_mut(p).hand.push(c);
            }
            Ok(paid)
        })?
        .was_cast()
    {
    } else {
        g.player_mut(p).exile.push(c);
        each_opp_loses(g, p, 2)?;
    }
    Ok(())
}

fn chandra_rr(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    g.player_mut(p).mana.add(Kind::R, 2);
    Ok(())
}

fn small_creature(g: &Game, m: PermId) -> bool {
    etgh(g, m) <= 4
}

fn chandra_minus_val(g: &Game, p: PlayerId, _src: PermId) -> Option<f64> {
    let t = best_opp_creature(g, p, |m| small_creature(g, m))?;
    if pval(g, t) >= 4.0 { Some(pval(g, t) - 2.0) } else { None }
}

fn chandra_minus(g: &mut Game, p: PlayerId, src: PermId) -> Res {
    // (Python passes None on to apply_removal when nothing is left to hit; that can't happen right after the value)
    match best_opp_creature(g, p, |m| small_creature(g, m)) {
        Some(t) => crate::engine::life::removal_damage(g, p, Some(src), t, 4, None).map(|_| ()),
        None => Ok(()),
    }
}

/// rules.ult's -7 for Chandra: the emblem (5 damage per spell you cast)
fn chandra_ult(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    give_emblem(g, p, "chandra");
    Ok(())
}

/// Chandra, Torch of Defiance: both +1s, -3 for 4 damage, -7 emblem. The -7 is rules.py's (`rules.ult` appends it
/// to t4's list); the whole list is registered here.
static CHANDRA: [WalkerAb; 4] = [
    WalkerAb { delta: 1, label: "exile top: cast it or 2 damage each", val: always_3, eff: chandra_plus },
    WalkerAb { delta: 1, label: "RR", val: always_1, eff: chandra_rr },
    WalkerAb { delta: -3, label: "4 damage to a creature", val: chandra_minus_val, eff: chandra_minus },
    WalkerAb { delta: -7, label: "emblem", val: always_9, eff: chandra_ult },
];

// ======================================================== Chulane, Teller of Tales (and Aluren)
/// creature spells: draw, then a land from hand onto the battlefield (the bounce activation is only part of the
/// Aluren combo)
fn chulane(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    if caster != owner(g, src) || !g.db.get(c).creature {
        return Ok(());
    }
    if !trigger_window(g, caster, Some(src), "draw a card, then put a land onto the battlefield", None)? {
        return Ok(());
    }
    draw(g, caster, 1, false)?;
    crate::impls::t1::put_land(g, caster)
}

/// Aluren (Approximate: creature spells with MV 3 or less are free for everyone; the flash part is ignored; the
/// Chulane loop is a combo)
fn aluren(g: &Game, _src: Src, _caster: PlayerId, c: CardId) -> i32 {
    let d = g.db.get(c);
    if d.creature && d.cmc <= 3 { -99 } else { 0 }
}

/// t4._self_bounce: as it enters, return a permanent you control to hand: your best enters-the-battlefield one
/// (`pred_other`), or itself
fn self_bounce(g: &mut Game, src: Src, m: PermId, pred_other: fn(&Game, PermId) -> bool) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if !trigger_window(g, o, Some(src), "return a permanent you control to hand", None)? {
        return Ok(());
    }
    let mine: Vec<PermId> =
        g.player(o).perms.iter().copied().filter(|&x| x != src && pred_other(g, x) && !g.perm(x).is_cmd).collect();
    let etb_value = |cd: CardId| crate::dsl::etb_value(g, cd) as f64;
    let cands: Vec<PermId> = mine
        .into_iter()
        .filter(|&x| {
            g.perm(x).cd.is_some_and(|cd| g.registry.get(cd).is_some_and(|i| i.etb.is_some()) || etb_value(cd) > 0.0)
        })
        .collect();
    let tgt = max_by(&cands, |x| etb_value(g.perm(x).cd.unwrap())).unwrap_or(src);
    if !controls(g, o, tgt) {
        return Ok(());
    }
    if g.perm(tgt).token { leave(g, tgt) } else { bounce(g, tgt) }
}

fn creature_pred(g: &Game, x: PermId) -> bool {
    g.is_creature(x)
}

fn nonland_card_pred(g: &Game, x: PermId) -> bool {
    g.perm(x).cd.is_some_and(|c| !g.db.get(c).land)
}

/// Shrieking Drake (Approximate: returns your best ETB creature, or itself)
fn shrieking_drake(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    self_bounce(g, src, m, creature_pred)
}

/// Whitemane Lion (Approximate: returns your best ETB creature, or itself)
fn whitemane(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    self_bounce(g, src, m, creature_pred)
}

/// Kor Skyfisher (Approximate: returns your best ETB permanent, or itself)
fn skyfisher(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    self_bounce(g, src, m, nonland_card_pred)
}

/// Consecrated Sphinx (Approximate: draws two per opponent draw, capped by library size)
fn sphinx(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = owner(g, src);
    let k = intern(&format!("sphinx{}{}{}", src.0, g.player(p).key, g.player(p).draw_n));
    if p != o
        && fresh(g, o, k)
        && trigger_window(g, o, Some(src), "you may draw two cards", Some(4.0))?
        && once_per_turn(g, o, k)
    {
        if human_of(g, o).is_some() {
            let who = g.player(p).name;
            if choices::yes_no(g, o, &format!("Consecrated Sphinx: {who} drew. Draw two cards?"))? {
                draw(g, o, 2, false)?;
            }
        } else if crate::ai::guards::may_draw_keeping(g, o, 2, 13)
            && g.sphinx_depth < 4
            && !(crate::impls::t6_plans::is_t6(g, o) && g.player(o).hand.len() >= 10)
        {
            // (Tier 6: a player with ten cards in hand stops taking the draws; two Sphinxes otherwise drew both players
            // to 60 cards)
            g.sphinx_depth += 1; // two Sphinxes feed each other: stop after a few rounds
            let r = draw(g, o, 2, false);
            g.sphinx_depth -= 1;
            r?;
        }
    }
    Ok(())
}

/// Hullbreaker Horror (Approximate: uncounterable; each of your spells bounces the best opposing nonland permanent)
fn hullbreaker(g: &mut Game, src: Src, caster: PlayerId, _c: CardId) -> Res {
    if caster != owner(g, src) {
        return Ok(());
    }
    let ai = |g: &Game| {
        let legal = |t: PermId| crate::engine::values::may_target(g, caster, colors_of(g, src), t);
        best_opp_nonland(g, caster, legal).filter(|&t| pval(g, t) >= 3.0).map(|t| TrigChoice {
            modes: 2,
            targets: vec![(1, Tgt::Perm(t))],
            had_targets: true,
            ..Default::default()
        })
    };
    let spells = |g: &Game| -> Vec<Tgt> {
        let theirs = |it: &&StackItem| !it.countered && it.kind == StackKind::Spell && it.controller != caster;
        g.stack.iter().rev().filter(theirs).map(|it| Tgt::Item(it.id)).collect()
    };
    let spell_legal = |g: &Game, t: Tgt| spells(g).contains(&t);
    let perms = |g: &Game| -> Vec<Tgt> {
        let colors = colors_of(g, src);
        let all = g.players.iter().filter(|x| x.alive).flat_map(|x| x.perms.iter().copied());
        all.filter(|&m| crate::engine::values::may_target(g, caster, colors, m)).map(Tgt::Perm).collect()
    };
    let perm_legal = |g: &Game, t: Tgt| perms(g).contains(&t);
    let slots = [
        Slot::one("Hullbreaker Horror: return which spell?", &spells, &spell_legal).in_mode(0),
        Slot::one("Hullbreaker Horror: return which nonland permanent?", &perms, &perm_legal).in_mode(1),
    ];
    let labels = ["return target spell you don't control", "return target nonland permanent"];
    let modes = Modes { labels: &labels, min: 0, max: 1, each: "" };
    let what = "return a spell or nonland permanent";
    let spec = Spec::modal(modes, &slots);
    let Some(ch) = target_window(g, caster, Some(src), what, Some(5.0), &spec, &ai)? else { return Ok(()) };
    if let Some(Tgt::Item(id)) = ch.slot(0).next() {
        let cd = g.perm(src).cd;
        if let Some(cd) = cd {
            crate::engine::stack::resolve_counter(g, caster, cd, id)?; // returned, not countered
        }
    } else if let Some(t) = ch.perm(1)
        && g.perm(t).on_bf
    {
        bounce(g, t)?;
    }
    Ok(())
}

// ======================================================== Prosper, Tome-Bound (Treasure, impulse draw)
/// end step: exile the top card, playable until the end of your next turn
fn prosper(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p == owner(g, src)
        && !g.player(p).library.is_empty()
        && trigger_window(g, p, Some(src), "exile the top card, play it until next turn", None)?
        && let Some(c) = g.player_mut(p).library.pop()
    {
        let pl = g.player_mut(p);
        pl.hand.push(c);
        pl.seen.insert(c);
        let t = pl.turns + 1;
        pl.impulse_long.push((c, t));
    }
    Ok(())
}

/// a Treasure whenever you play a card from exile (Prosper, Laelia, Valakut, Siege, Reckless Impulse ...)
fn prosper_treasure(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    if caster == owner(g, src)
        && crate::impls::t45_prosper::cast_from_exile(g, caster, c) // a cascade's or Etali's card too
        && trigger_window(g, caster, Some(src), "create a Treasure", None)?
    {
        make_artifact_tokens(g, caster, "Treasure", 1)?;
    }
    Ok(())
}

/// Reckless Impulse: the top two cards, playable until the end of your next turn
fn reckless(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    for _ in 0..2 {
        if let Some(x) = g.player_mut(p).library.pop() {
            let pl = g.player_mut(p);
            pl.hand.push(x);
            pl.seen.insert(x);
            let t = pl.turns + 1;
            pl.impulse_long.push((x, t));
        }
    }
    Ok("gy")
}

/// the creatures that died this turn (t4's `g.deaths_turn[turn_stamp(g)]`)
fn deaths_now(g: &Game) -> i32 {
    match g.deaths_turn {
        Some((st, n)) if st == g.turn_stamp() => n,
        _ => 0,
    }
}

/// Mahadi, Emporium Master (Approximate: counts deaths while it is on the battlefield): a Treasure per creature that
/// died this turn
fn mahadi(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p == owner(g, src)
        && deaths_now(g) != 0
        && trigger_window(g, p, Some(src), "a Treasure per creature that died", None)?
    {
        make_artifact_tokens(g, p, "Treasure", deaths_now(g))?;
    }
    Ok(())
}

fn mahadi_count(g: &mut Game, _src: Src, m: PermId, _cause: Sym) -> Res {
    if g.is_creature(m) {
        let st = g.turn_stamp();
        g.deaths_turn = Some((st, deaths_now(g) + 1));
    }
    Ok(())
}

/// Ragavan, Nimble Pilferer: a Treasure, and the top card of that player's library exiled; "you may cast it this turn" (a
/// land can't be cast). Any card type: the card is held in p's hand as an impulse card (`impulse`: the end step sends
/// what was not cast back to its owner's exile), so the AI's usual cast logic and a person's hand list both reach it.
/// Its mana is ordinary (not "of any type"; unlike Opposition Agent's cards it is not in `agent_ids`). The old code
/// cast a permanent card at once and never an instant or sorcery.
fn ragavan(g: &mut Game, src: Src, p: PlayerId, a: PermId, d: PlayerId, _dmg: i32) -> Res {
    if a != src || !trigger_window(g, p, Some(src), "create a Treasure, exile the top card", Some(4.0))? {
        return Ok(());
    }
    make_artifact_tokens(g, p, "Treasure", 1)?;
    if let Some(c) = g.player_mut(d).library.pop() {
        if g.db.get(c).land {
            g.player_mut(d).exile.push(c); // a land can't be cast
        } else {
            // held in p's hand until the end step; `stolen` makes it the owner's card when it resolves or goes back
            let pl = g.player_mut(p);
            pl.hand.push(c);
            pl.stolen.insert(c, d);
            pl.impulse.push(c);
            crate::glog!(g, "    {} exiles {} (Ragavan): it may cast it this turn", pname(g, p), g.db.get(c).name);
        }
    }
    Ok(())
}

/// Xorn (Approximate: an extra Treasure for hooked Treasure makers)
fn xorn(g: &mut Game, src: Src, p: PlayerId, kinds: &[Sym], _n: i32) -> Res {
    if p == owner(g, src) && kinds.contains(&"Treasure") {
        g.player_mut(p).treasures += 1;
    }
    Ok(())
}

/// Reckless Fireweaver (Approximate: artifact tokens made by hooks trigger it; cast artifacts do not)
fn fireweaver(g: &mut Game, src: Src, p: PlayerId, _kinds: &[Sym], n: i32) -> Res {
    if p == owner(g, src) && trigger_window(g, p, Some(src), &format!("{n} damage to each opponent"), None)? {
        each_opp_loses(g, p, n)?;
    }
    Ok(())
}

/// Dark Confidant: reveal the top card at upkeep, lose life equal to its mana value
fn bob(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p == owner(g, src)
        && !g.player(p).library.is_empty()
        && trigger_window(g, p, Some(src), "reveal the top card, lose life equal to its mv", None)?
        && let Some(c) = g.player_mut(p).library.pop()
    {
        g.player_mut(p).hand.push(c);
        let n = g.db.get(c).cmc as i32;
        lose_life(g, p, n, Some(p), "other", None)?;
    }
    Ok(())
}

/// Tavern Scoundrel: {1}, {T}, sacrifice another permanent: flip a coin; win: two Treasures
fn scoundrel(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    let pl = g.player(p);
    if x.tapped
        || x.sick
        || post.is_none()
        || !can_pay(g, p, 1, "", false)
        || (pl.treasures == 0 && pl.foods == 0 && pl.clues == 0)
    {
        return Ok(vec![]);
    }
    Ok(vec![ability(1.0, "Tavern Scoundrel flip".into(), src, scoundrel_go, 0)])
}

fn scoundrel_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if g.perm(src).tapped || !can_pay(g, p, 1, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 1, "", false)? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    sac_worst_permanent(g, p, Some(src))?;
    if !ability_window(g, p, Some(src), "flip a coin", None, None)? {
        return Ok(true);
    }
    if g.rng.random() < 0.5 {
        make_artifact_tokens(g, p, "Treasure", 2)?;
    }
    Ok(true)
}

/// Sticky Fingers (Approximate: menace and a Treasure on combat damage; the draw on death is ignored)
static STICKY: AuraSpec = AuraSpec { kws: &["menace"], ..AURA };

fn sticky(g: &mut Game, src: Src, _p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    let o = owner(g, src);
    if g.perm(src).attached == Some(a) && trigger_window(g, o, Some(src), "create a Treasure", None)? {
        make_artifact_tokens(g, o, "Treasure", 1)?;
    }
    Ok(())
}

/// t4._obnix_plus: each opponent loses 2 life or discards
fn obnix_plus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    for q in opps(g, p) {
        let (hand, life) = (!g.player(q).hand.is_empty(), g.player(q).life);
        if hand && life > 12 {
            lose_life(g, q, 2, Some(p), "drain", None)?;
        } else if hand {
            discard_worst(g, q, 1)?;
        } else {
            lose_life(g, q, 2, Some(p), "drain", None)?;
        }
    }
    Ok(())
}

fn draw2(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    draw(g, p, 2, false)
}

/// Ob Nixilis, the Adversary (Approximate: casualty copy not used)
static OBNIX: [WalkerAb; 2] = [
    WalkerAb { delta: 1, label: "each opponent loses 2 or discards", val: always_2_5, eff: obnix_plus },
    WalkerAb { delta: -2, label: "draw", val: always_2, eff: draw2 },
];

// ======================================================== GAA and control staples
/// t4._imprintable: an instant with mana value 2 or less that isn't a counterspell
fn imprintable(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    d.instant && d.cmc <= 2 && !d.tag(Tag::Ctr)
}

/// imprint: you may exile an instant with mana value 2 or less from your hand. A person chooses (any such instant, or
/// none); the AI takes Dramatic Reversal if in hand, else the best removal / card-draw instant that isn't a counterspell
fn scepter_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    let human = crate::human::is_human(g, o);
    let cands = |g: &Game| -> Vec<CardId> {
        g.player(o)
            .hand
            .iter()
            .copied()
            .filter(|&c| if human { g.db.get(c).instant && g.db.get(c).cmc <= 2 } else { imprintable(g, c) })
            .collect()
    };
    if cands(g).is_empty() || !trigger_window(g, o, Some(src), "imprint an instant", None)? {
        return Ok(());
    }
    let cs = cands(g);
    let pick = if human {
        let labels: Vec<String> = cs.iter().map(|&c| name(g, c).to_string()).collect();
        let prompt = "Isochron Scepter: exile which instant from your hand?";
        crate::human::choices::choose(g, o, "choose", prompt, &labels, Some("imprint nothing"), None)?.map(|k| cs[k])
    } else {
        first_max(&cs, |c| {
            (name(g, c) == "Dramatic Reversal", g.db.get(c).tags.has(Tag::Rem), card_worth(g, o, c, false))
        })
    };
    let Some(c) = pick else { return Ok(()) };
    let pl = g.player_mut(o);
    remove_first(&mut pl.hand, c);
    pl.exile.push(c);
    g.perm_mut(src).data.set(DataKey::Imprint, Val::Card(c));
    crate::glog!(g, "    Isochron Scepter imprints {}", name(g, c));
    Ok(())
}

/// the imprinted card (`src.data.get('imprint')`)
fn imprinted(g: &Game, src: PermId) -> Option<CardId> {
    match g.perm(src).data.get(DataKey::Imprint) {
        Some(Val::Card(c)) => Some(*c),
        _ => None,
    }
}

/// {2}, {T}: cast a copy of the imprinted card (the AI's Reversal loop is in the combo framework; a person activates it
/// whenever they can pay, the Reversal loop included)
fn scepter_use(g: &mut Game, src: Src, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if p != owner(g, src)
        || g.perm(src).tapped
        || g.perm(src).data.is_empty()
        || !can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 2, 0), "", false)
    {
        return Ok(vec![]);
    }
    let Some(c) = imprinted(g, src) else { return Ok(vec![]) };
    if crate::human::is_human(g, p) {
        // a counterspell needs a spell to counter
        if g.db.get(c).tag(Tag::Ctr) && !g.stack.iter().any(|it| it.kind == crate::state::StackKind::Spell) {
            return Ok(vec![]);
        }
        return Ok(vec![ability(1.0, format!("Isochron Scepter ({})", name(g, c)), src, scepter_go, -1)]);
    }
    if name(g, c) == "Dramatic Reversal" || !cast_allowed(g, p, c, "exile") {
        return Ok(vec![]);
    }
    let (u, target) = match scepter_target(g, p, c) {
        Some(Some(t)) => (2.0 + pval(g, t), Some(t)),
        Some(None) => return Ok(vec![]),
        None => (1.5 + card_worth(g, p, c, false) / 10.0, None),
    };
    let arg = target.map_or(-1, |t| t.0 as i64);
    Ok(vec![ability(u, format!("Isochron Scepter ({})", name(g, c)), src, scepter_go, arg)])
}

/// a removal card's best target worth casting a copy at: None for a card that isn't removal, Some(None) when no
/// target is worth it
fn scepter_target(g: &Game, p: PlayerId, c: CardId) -> Option<Option<PermId>> {
    let t = &g.db.get(c).tags;
    let rem = t.str(Tag::Rem)?;
    let tg = legal_targets(g, p, rem, t.str(Tag::Tgt).unwrap_or("c"), t.has(Tag::Mv4), Some(c));
    let best = max_by(&tg, |m| pval(g, m));
    Some(best.filter(|&b| pval(g, b) >= 3.0))
}

fn scepter_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let cost = crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 2, 0); // Forensic Gadgeteer
    if g.perm(src).tapped || !can_pay(g, p, cost, "", false) {
        return Ok(false);
    }
    let Some(c) = imprinted(g, src) else { return Ok(false) };
    let mut asked = Ctx { target: (arg >= 0).then_some(PermId(arg as u32)), ..Ctx::default() };
    if !crate::engine::cast::will_cast(g, p, c, "lib", "copy", &mut asked)? {
        return Ok(false); // the copy would not be cast: nothing is activated
    }
    if !pay(g, p, cost, "", false)? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    let n = name(g, c).to_string();
    let name = format!("cast a copy of {n}");
    crate::engine::stack::ability_run(g, p, Some(src), None, &name, None, None, |g| scepter_copy(g, p, c, arg))?;
    Ok(true)
}

/// Dramatic Reversal: untap all nonland permanents you control (a stun counter comes off instead)
fn reversal(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    for m in g.player(p).perms.clone() {
        let stun = g.perm(m).data.int(DataKey::Stun);
        if g.perm(m).phased || !g.perm(m).tapped {
        } else if stun > 0 {
            g.perm_mut(m).data.set(DataKey::Stun, Val::Int(stun - 1));
        } else {
            g.perm_mut(m).tapped = false;
        }
    }
    Ok("gy")
}

/// Isochron Scepter's ability as it resolves
fn scepter_copy(g: &mut Game, p: PlayerId, c: CardId, arg: i64) -> Res {
    let n = self::name(g, c).to_string();
    // the copy is cast from exile as the ability resolves: what stops that cast stops it (Rule of Law, Drannith
    // Magistrate)
    // (and it is cast while the ability resolves, never when a sorcery could be: Teferi, Time Raveler)
    if !cast_allowed(g, p, c, "exile") || !crate::impls::line_check::instant_speed_ok(g, p) {
        crate::glog!(g, "    the copy of {} can't be cast", n);
        return Ok(());
    }
    // the {2} paid for the Scepter is not mana spent on the copy
    crate::engine::cast::clear_mana_record(g);
    // the copy is a spell but no card (zone "copy"): wherever it goes it ceases to exist, and no card of its name moves
    if crate::human::is_human(g, p) {
        person_copy(g, p, c)?;
    } else {
        crate::glog!(g, "  {} casts a copy of {} with Isochron Scepter", pname(g, p), n);
        let ctx = Ctx { target: (arg >= 0).then_some(PermId(arg as u32)), ..Ctx::default() };
        cast_card(g, p, c, "copy", ctx)?;
    }
    Ok(())
}

/// a person casts the copy without paying its mana cost: a counterspell at a spell they pick, any other instant with the
/// targets and additional costs they choose; or they don't
fn person_copy(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let n = name(g, c).to_string();
    if g.db.get(c).tag(Tag::Ctr) {
        let (id, _, also) = match crate::human::human::counter_target(g, p, c)? {
            Ok(x) => x,
            Err(_) => return Ok(()), // nothing to counter, or they chose not to
        };
        // a counterspell is cast from the hand: the copy stands in it for the cast, then ceases to exist where the cast
        // left it (the graveyard's last card: it goes there as it resolves or is countered, after what it did)
        g.player_mut(p).hand.push(c);
        // (paid already: there is no mana cost to pay)
        let mark = g.trig_queue.len();
        let r = crate::engine::stack::cast_counter_spell_paid(g, p, c, id, &also, None, None, mark);
        let pl = g.player_mut(p);
        if r? {
            if pl.gy.last() == Some(&c) {
                pl.gy.pop();
            }
        } else if let Some(i) = pl.hand.iter().rposition(|&x| x == c) {
            pl.hand.remove(i);
        }
        return Ok(());
    }
    let Some((ctx, costs)) = crate::human::triggers_t1::free_cast(g, p, c)? else { return Ok(()) };
    crate::human::specs::pay_costs(g, p, c, &costs)?;
    crate::glog!(g, "  {} casts a copy of {} with Isochron Scepter", pname(g, p), n);
    cast_card(g, p, c, "copy", ctx)?;
    Ok(())
}

/// t4._scepter_prio: with Dramatic Reversal in hand; held while the Reversal is still in the library
fn scepter_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let pl = g.player(p);
    if pl.hand.iter().any(|&x| name(g, x) == "Dramatic Reversal") {
        return 62;
    }
    if pl.library.iter().any(|&x| name(g, x) == "Dramatic Reversal") {
        return 0; // wait for the Reversal
    }
    if pl.hand.iter().any(|&x| imprintable(g, x) && g.db.get(x).tags.has(Tag::Rem)) { 30 } else { 0 }
}

// ------------------------------------------------------------------ the life-gain / life-loss loop
// One mechanism for every drain (`DRAINERS`, hand-written or compiled) and every feeder (`FEEDERS`): each effect
// finishes for all its players with `Game::resolving` held, so what it triggers waits in the queue and the loop runs as a
// list of effects, never as calls nested in one another. The record of a loop is its controller's (`LoopRecord`).

/// Past this many steps of one player's loop in one turn (a drain, or the life gained from one) the rest of it is taken at
/// once, as a shortcut (CR 732.2a): a drain takes the rest of the life of the opponents it reaches and who can die
const LOOP_STEPS: u32 = 40;
/// "Whenever you gain life, ... opponent(s) lose ... life"
pub const DRAINERS: [&str; 6] = [
    "Sanguine Bond",
    "Vito, Thorn of the Dusk Rose",
    "Enduring Tenacity",
    "Marauding Blight-Priest",
    "Starscape Cleric",
    "South Wind Avatar",
];
/// "Whenever an opponent loses life, you gain that much life"
pub const FEEDERS: [&str; 2] = ["Exquisite Blood", "Bloodthirsty Conqueror"];

/// This turn's drain loops: (the turn, the loop steps of all players in it, and by seat that player's loop steps and the
/// opponent a person named for their loop)
pub type LoopRecord = (Option<TurnStamp>, u32, Vec<(u32, Option<PlayerId>, bool)>);

/// permanent m is one of the loop's drains
pub fn is_drainer(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| DRAINERS.contains(&&*g.db.get(c).name))
}

/// p has both halves of the loop on the battlefield
fn loop_closed(g: &Game, p: PlayerId) -> bool {
    let has = |names: &[&str]| {
        g.player(p).perms.iter().any(|&m| {
            let x = g.perm(m);
            !x.phased && !x.neutered && x.cd.is_some_and(|c| names.contains(&&*g.db.get(c).name))
        })
    };
    has(&DRAINERS) && has(&FEEDERS)
}

/// a permanent of p's left the battlefield: where that opened p's loop, the opponent named for it is forgotten (a loop
/// closed again is a new one, and its first drain asks for its target)
pub fn loop_opened(g: &mut Game, p: PlayerId) {
    let (_, named, windowed) = loop_steps(g, p);
    if (named.is_some() || windowed) && !loop_closed(g, p) {
        let r = loop_record(g, p);
        (r.1, r.2) = (None, false);
    }
}

/// losing all of its life would take q out of the game
pub fn can_die(g: &Game, q: PlayerId) -> bool {
    g.player(q).alive
        && !g.player(q).life_locked
        && !crate::impls::t0_giada::cant_lose(g, q)
        && !crate::impls::t6_stax::grace_active(g, q)
        && !crate::impls::tymna_cards::unlife(g, q)
}

/// (p's loop steps this turn, the opponent a person named for p's loop, whether the table had its window on it)
fn loop_steps(g: &Game, p: PlayerId) -> (u32, Option<PlayerId>, bool) {
    if g.drain_loop.0 != Some(g.turn_stamp()) {
        return (0, None, false);
    }
    g.drain_loop.2.get(p.0 as usize).copied().unwrap_or((0, None, false))
}

/// p's record for this turn
fn loop_record(g: &mut Game, p: PlayerId) -> &mut (u32, Option<PlayerId>, bool) {
    let st = g.turn_stamp();
    if g.drain_loop.0 != Some(st) {
        g.drain_loop = (Some(st), 0, vec![]);
    }
    let n = g.players.len();
    g.drain_loop.2.resize(n, (0, None, false));
    &mut g.drain_loop.2[p.0 as usize]
}

fn loop_step(g: &mut Game, p: PlayerId) {
    loop_record(g, p).0 += 1;
    g.drain_loop.1 = g.drain_loop.1.saturating_add(1);
}

/// p's loop is closed and has gone on past the shortcut
fn loop_long(g: &Game, p: PlayerId) -> bool {
    loop_closed(g, p) && loop_steps(g, p).0 >= LOOP_STEPS
}

/// a drain of p's that targets (Sanguine Bond, Vito, Enduring Tenacity: black) can target q: shroud, hexproof,
/// protection from everything and Veil of Summer's hexproof from black
pub(crate) fn drain_targets(g: &Game, p: PlayerId, q: PlayerId) -> bool {
    // (`player_legal` reads hexproof and shroud already: Veil of Summer's hexproof from black is what is left)
    choice::player_legal(g, p, q, &|_, _| true) && (q == p || !crate::engine::values::veil_shield(g, q))
}

/// the opponents a drain of p's can take out of the game: they can die, and a drain that targets can target them
fn drain_reach(g: &Game, p: PlayerId, targeted: bool) -> Vec<PlayerId> {
    g.opps(p).filter(|&q| can_die(g, q) && (!targeted || drain_targets(g, p, q))).collect()
}

/// p can use the free sacrifice outlet now (an altar's mana ability, any other outlet's ability)
pub(crate) fn outlet_usable(g: &Game, p: PlayerId, outlet: PermId) -> bool {
    let n = g.perm(outlet).cd.map_or("", |c| &*g.db.get(c).name);
    if ["Ashnod's Altar", "Phyrexian Altar", "Skirk Prospector"].contains(&n) {
        super::line_check::mana_works(g, p, outlet)
    } else {
        super::line_check::works(g, p, outlet)
    }
}

/// How p can break the loop: (an outlet, a creature to sacrifice to it) where one side of the loop is all creatures p
/// can sacrifice (an enchantment left on that side would keep it going). `casts`: cards of the loop still to be cast.
pub(crate) fn loop_break(g: &Game, p: PlayerId, casts: &[CardId]) -> Option<(PermId, Option<PermId>)> {
    let outlets = crate::impls::common::outlets(g, p);
    for side in [&DRAINERS[..], &FEEDERS[..]] {
        let named = |c: CardId| side.contains(&&*g.db.get(c).name);
        let out: Vec<PermId> = g
            .player(p)
            .perms
            .iter()
            .copied()
            .filter(|&m| super::line_check::live(g, m) && g.perm(m).cd.is_some_and(named))
            .collect();
        let held: Vec<CardId> = casts.iter().copied().filter(|&c| named(c)).collect();
        let all_go = out.iter().all(|&m| g.is_creature(m) && !crate::engine::values::no_sac(g, m))
            && held.iter().all(|&c| g.db.get(c).creature);
        if (out.is_empty() && held.is_empty()) || !all_go {
            continue;
        }
        let outlet = outlets.iter().copied().find(|&m| !out.contains(&m) && outlet_usable(g, p, m));
        if let Some(outlet) = outlet {
            return Some((outlet, out.first().copied()));
        }
    }
    None
}

/// Once p's drain reaches nobody who can die: an opponent whose life can't change, or who can't be targeted, ends the
/// loop (nothing more happens). One who loses life without losing the game keeps it going for ever: p breaks it with a
/// sacrifice (a person has priority to), and a mandatory loop nobody stops is a draw (CR 104.4b, 732.4).
fn loop_spent(g: &mut Game, p: PlayerId, targeted: bool) -> Res<bool> {
    if !loop_long(g, p) || !drain_reach(g, p, targeted).is_empty() {
        return Ok(false);
    }
    let endless = super::line_check::can_gain(g, p)
        && g.opps(p).any(|q| !g.player(q).life_locked && (!targeted || drain_targets(g, p, q)));
    if !endless || g.over {
        return Ok(true);
    }
    if crate::human::is_human(g, p) {
        crate::human::human::loop_priority(g, p)?;
    } else if let Some((outlet, Some(half))) = loop_break(g, p, &[]) {
        crate::impls::common::sac_through(g, p, outlet, half)?;
        return Ok(true);
    }
    for q in g.after(p).collect::<Vec<_>>() {
        if g.player(q).alive && crate::human::is_human(g, q) {
            crate::human::human::loop_priority(g, q)?;
        }
    }
    if loop_closed(g, p) && !g.over {
        // a draw: no winner, and not the turn cap's "timeout"
        g.over = true;
        g.winner = None;
        g.wintype = Some("draw");
        g.trig_queue.clear();
        crate::glog!(g, "*** mandatory drain loop: the game is a draw (CR 104.4b)");
    }
    Ok(true)
}

/// one effect of the loop: all of it happens, then the state-based actions, and only then what it triggered (CR 603.3)
fn held(g: &mut Game, f: impl FnOnce(&mut Game) -> Res) -> Res {
    g.resolving += 1;
    let r = f(g).and_then(|()| crate::engine::life::check_state(g));
    g.resolving -= 1;
    r
}

/// the effect of one drain of p's: each of `hit` loses n life; past the shortcut, those who can die lose all they have.
/// Whether the loop is closed is read here, after the table had its window
fn drain(g: &mut Game, p: PlayerId, hit: &[PlayerId], n: i32, targeted: bool) -> Res {
    // past the shortcut the rest of the loop is taken at once: everyone it would take out answers it first, before
    // anyone is gone (the life each drain is for is still the loop's own)
    if loop_long(g, p) && !loop_steps(g, p).2 {
        loop_record(g, p).2 = true;
        for q in g.after(p).collect::<Vec<_>>() {
            if can_die(g, q) {
                crate::engine::zones::loop_window(g, p, q)?;
                if g.over {
                    return Ok(());
                }
            }
        }
    }
    // read again after the windows: a loop that was opened drains once, and a targeted drain needs a legal target
    let long = loop_long(g, p);
    let hit: Vec<PlayerId> =
        hit.iter().copied().filter(|&q| g.player(q).alive && (!targeted || drain_targets(g, p, q))).collect();
    let hit = &hit[..];
    if loop_closed(g, p) {
        loop_step(g, p);
    }
    held(g, |g| {
        for &q in hit {
            let k = if long && can_die(g, q) { n.max(g.player(q).life) } else { n };
            lose_life(g, q, k, Some(p), "drain", None)?;
        }
        Ok(())
    })
}

/// "each opponent loses N life" on a life gain (Marauding Blight-Priest, Starscape Cleric, South Wind Avatar)
pub fn drain_each(g: &mut Game, p: PlayerId, n: i32) -> Res {
    if loop_spent(g, p, false)? {
        return Ok(());
    }
    let opps: Vec<PlayerId> = g.opps(p).collect();
    drain(g, p, &opps, n, false)
}

/// Sanguine Bond: your life gain drains an opponent
fn bond(g: &mut Game, src: Src, p: PlayerId, n: i32) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    if p == o && g.opps(p).next().is_some() {
        bond_drain(g, o, src, n, "Sanguine Bond", &format!("an opponent loses {n} life"))?;
    }
    Ok(())
}

/// "target opponent loses N life" (Sanguine Bond, Vito, Enduring Tenacity): the target is chosen as the trigger goes on the
/// stack (CR 601.2c; a person is asked when there is more than one opponent, and in a loop only once for each, and again
/// when the one they named can't die or can't be targeted any more) and must still be a legal target as it resolves (CR
/// 608.2b: an opponent who left the game, or who gained hexproof, means nothing happens). Past the shortcut only an
/// opponent the loop can take out is offered
pub fn bond_drain(g: &mut Game, p: PlayerId, src: PermId, n: i32, card: &str, name: &str) -> Res {
    if loop_spent(g, p, true)? {
        return Ok(());
    }
    let closed = loop_closed(g, p);
    let long = loop_long(g, p);
    let named = loop_steps(g, p).1.filter(|&q| closed && can_die(g, q) && drain_targets(g, p, q));
    let label = format!("{card}: which opponent loses {n} life?");
    let cands = |g: &Game| match named {
        Some(q) => vec![Tgt::Player(q)],
        None if long => drain_reach(g, p, true).into_iter().map(Tgt::Player).collect(),
        None => choice::players_where(g, p, &|g, q| q != p && drain_targets(g, p, q)),
    };
    let legal = |g: &Game, t: Tgt| matches!(t, Tgt::Player(q) if q != p && drain_targets(g, p, q));
    let slot = Slot::one(&label, &cands, &legal);
    let ai = |g: &Game| bond_pick(g, p, n).map(TrigChoice::of_player);
    let Some(ch) = target_window(g, p, Some(src), name, Some(5.0), &Spec::single(&slot), &ai)? else { return Ok(()) };
    let Some(q) = ch.player(0) else { return Ok(()) };
    if loop_spent(g, p, true)? {
        return Ok(());
    }
    if loop_closed(g, p) && crate::human::is_human(g, p) {
        loop_record(g, p).1 = Some(q);
    }
    drain(g, p, &[q], n, true)
}

/// the AI's opponent who loses the life: one it kills, else the most threatening, of the opponents it may target (in a
/// loop, of those who can die, when there is one). Pure.
pub fn bond_pick(g: &Game, p: PlayerId, n: i32) -> Option<PlayerId> {
    let mut os: Vec<PlayerId> = choice::players_where(g, p, &|g, q| q != p && drain_targets(g, p, q))
        .into_iter()
        .filter_map(|t| if let Tgt::Player(q) = t { Some(q) } else { None })
        .collect();
    if loop_closed(g, p) && os.iter().any(|&q| can_die(g, q)) {
        os.retain(|&q| can_die(g, q));
    }
    let dead: Vec<PlayerId> = os.iter().copied().filter(|&q| crate::engine::life::would_die(g, q, n)).collect();
    if !dead.is_empty() {
        return max_by(&dead, |q| threat(g, p, q));
    }
    max_by(&os, |q| threat(g, p, q))
}

/// the life Exquisite Blood and Bloodthirsty Conqueror give o for an opponent's loss of n
pub fn feed(g: &mut Game, o: PlayerId, n: i32) -> Res {
    if !loop_closed(g, o) {
        return gain(g, o, n); // nothing turns the gain back into a loss
    }
    loop_step(g, o);
    held(g, |g| gain(g, o, n))
}

/// Exquisite Blood: opponents' life loss gains you life
fn blood(g: &mut Game, src: Src, p: PlayerId, n: i32) -> Res {
    let o = owner(g, src);
    if p != o && trigger_window(g, o, Some(src), &format!("gain {n} life"), Some(4.0))? {
        feed(g, o, n)?;
    }
    Ok(())
}

// ======================================================== Heliod, Sun-Crowned (replaces GAA IV in Tier 4)
/// t4.heliod_update: a creature (5/5) only while its controller's devotion to white is 5 or more
fn heliod_update(g: &mut Game, src: PermId) {
    let anim = devotion(g, owner(g, src), 'W') >= 5;
    let x = g.perm_mut(src);
    x.pow = 5;
    x.tgh = 5;
    x.data.set(DataKey::Anim, Val::Bool(anim));
}

fn heliod_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src || owner(g, m) == owner(g, src) {
        heliod_update(g, src);
    }
    Ok(())
}

fn heliod_sba(g: &mut Game, src: Src) -> Res {
    heliod_update(g, src);
    Ok(())
}

fn heliod_ind(_g: &Game, src: Src, m: PermId, kw: Sym) -> bool {
    kw == "indestructible" && m == src
}

/// the creatures and enchantments p controls that Heliod's counter can go on ("target creature or enchantment you
/// control": Heliod himself is an enchantment, a creature or not): on the battlefield, not phased out, no shroud, and not
/// protected from Heliod (protection from white: a permanent can't be targeted by a source with that quality)
fn heliod_targets(g: &Game, p: PlayerId, src: PermId) -> Vec<PermId> {
    let cols = crate::engine::values::colors_of(g, src);
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf
                && !x.phased
                && !crate::dsl::has_kw(g, m, "shroud")
                && !crate::engine::values::protected_from(g, m, cols)
                && (g.is_creature(m) || crate::engine::chars::card_types(g, m).has(crate::cards::Types::ENCHANTMENT))
        })
        .collect()
}

/// where the AI puts the counter: a Walking Ballista or Triskelion first (one more ping), then its best creature, then
/// Heliod himself, then any other enchantment
fn heliod_aim(g: &Game, src: PermId, cs: &[PermId]) -> PermId {
    let creatures: Vec<PermId> = cs.iter().copied().filter(|&m| m != src && g.is_creature(m)).collect();
    let pinger = creatures.iter().copied().find(|&m| matches!(card_name(g, m), "Walking Ballista" | "Triskelion"));
    pinger.or_else(|| max_by(&creatures, |m| pval(g, m))).or(cs.contains(&src).then_some(src)).unwrap_or(cs[0])
}

/// whenever you gain life: a +1/+1 counter on target creature or enchantment you control. A person picks it (the trigger
/// is mandatory); the target is chosen as the trigger goes on the stack, and the counter is lost if it is gone by the time
/// the trigger resolves.
fn heliod_gain(g: &mut Game, src: Src, p: PlayerId, _n: i32) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    let cs = heliod_targets(g, p, src);
    if cs.is_empty() {
        return Ok(());
    }
    if g.trig_probe {
        // only whether the trigger goes on the stack: its target is chosen (and a person asked) once, as it does
        return trigger_window(g, p, Some(src), "a +1/+1 counter on a creature or enchantment", None).map(|_| ());
    }
    let t = if human_of(g, p).is_some() {
        let prompt = "Heliod, Sun-Crowned: put a +1/+1 counter on which creature or enchantment you control?";
        crate::human::cards::pick_perm(g, p, "target", prompt, &cs, None)?.unwrap_or(cs[0])
    } else {
        heliod_aim(g, src, &cs)
    };
    if !trigger_window(g, p, Some(src), "a +1/+1 counter on a creature or enchantment", None)?
        || !heliod_targets(g, p, src).contains(&t)
    {
        return Ok(()); // countered, or the target is gone or no longer legal (protection gained in response)
    }
    repl::put_plus(g, t, 1);
    Ok(())
}

/// can Heliod `src` (p's) give `t` lifelink: another creature on the battlefield, not phased out, no shroud, no protection
/// from Heliod's colours, and not an opponent's creature with hexproof. Checked when the ability is chosen and again when
/// it resolves.
pub fn heliod_grant_legal(g: &Game, p: PlayerId, src: PermId, t: PermId) -> bool {
    let x = g.perm(t);
    t != src
        && x.on_bf
        && !x.phased
        && g.is_creature(t)
        && !crate::dsl::has_kw(g, t, "shroud")
        && (x.owner == p || !untargetable(g, t))
        && !crate::engine::values::protected_from(g, t, crate::engine::values::colors_of(g, src))
}

/// {1}{W}: another target creature gains lifelink until end of turn. The AI uses it in its first main phase on the
/// untapped creature that can attack with the most power (3 or more) and has no lifelink yet, with the mana left after its
/// plays, once a turn, and never while its plan or a held answer needs the mana: a Tier 6 plan's hold-up, or the card the AI
/// holds mana up for (`brain::hold_value`), whose cost must still be payable beside {1}{W} (Heliod's own counter on each
/// life gained is worth a little more than the life itself).
fn heliod_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if post != Some(false) || owner(g, src) != p || g.active != Some(p) || !x.on_bf || x.phased {
        return Ok(vec![]);
    }
    if crate::engine::values::used_for(g, src, DataKey::Once) || !can_pay(g, p, 1, "W", false) {
        return Ok(vec![]);
    }
    if crate::impls::t6_plans::hold_up(g, p).is_some_and(|u| u > 0.0) {
        return Ok(vec![]);
    }
    if let (Some(h), v) = crate::ai::brain::hold_value(g, p, &crate::ai::brain::Situation::new(g, p))
        && v > 0.0
    {
        let (gn, pips) = crate::engine::mana::seq_cost(g, p, &[h]);
        if !can_pay(g, p, gn + 1, &format!("{pips}W"), false) {
            return Ok(vec![]); // the held answer's mana stays up
        }
    }
    let cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let y = g.perm(m);
            heliod_grant_legal(g, p, src, m)
                && !y.tapped
                && !y.noatk
                && (!y.sick || crate::engine::combat::has_haste(g, m))
                && epow(g, m) >= 3
                && !crate::engine::life::has_lifelink(g, m)
        })
        .collect();
    let Some(t) = max_by(&cands, |m| epow(g, m) as f64) else { return Ok(vec![]) };
    let u = 0.5 + 0.15 * epow(g, t) as f64;
    Ok(vec![Opt {
        utility: u,
        label: format!("Heliod: {} gains lifelink", g.perm(t).name),
        act: Some(Action::Ability { src, f: heliod_grant, arg: t.0 as i64 }),
    }])
}

fn heliod_grant(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let t = PermId(arg as u32);
    if !g.perm(src).on_bf
        || owner(g, src) != p
        || !heliod_grant_legal(g, p, src, t)
        || !can_pay(g, p, 1, "W", false)
        || !crate::engine::values::once_for(g, src, DataKey::Once)
    {
        return Ok(false);
    }
    if !pay(g, p, 1, "W", false)? {
        return Ok(false);
    }
    crate::engine::stack::ability_run_on(
        g,
        p,
        src,
        "lifelink",
        t,
        move |g, m| g.is_creature(m) && m != src,
        |g, t| {
            if heliod_grant_legal(g, p, src, t) {
                crate::impls::partials::eot_kw(g, t, intern("lifelink"));
                crate::glog!(g, "    {} gains lifelink until end of turn (Heliod)", g.perm(t).name);
            }
            Ok(())
        },
    )?;
    Ok(true)
}

// ======================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    // ninjutsu and Yuriko's Ninjas
    r.card(db, "Satoru Umezawa")?.ninjutsu = Some(satoru);
    r.card(db, "Yuriko, the Tiger's Shadow")?.combat_damage = Some(yuriko);
    r.card(db, "Ingenious Infiltrator")?.combat_damage = Some(infiltrator);
    r.card(db, "Mistblade Shinobi")?.combat_damage = Some(mistblade);
    r.card(db, "Moon-Circuit Hacker")?.combat_damage = Some(hacker);
    r.card(db, "Prosperous Thief")?.combat_damage = Some(thief);
    r.card(db, "Mist-Syndicate Naga")?.combat_damage = Some(naga);
    r.card(db, "Ink-Eyes, Servant of Oni")?.combat_damage = Some(inkeyes);
    r.card(db, "Fallen Shinobi")?.combat_damage = Some(shinobi);
    r.card(db, "Silent-Blade Oni")?.combat_damage = Some(oni);
    r.card(db, "Higure, the Still Wind")?.combat_damage = Some(higure);
    r.card(db, "Thousand-Faced Shadow")?.ninjutsu = Some(thousand_faced);
    r.card(db, "Tetsuko Umezawa, Fugitive")?.grant_kw = Some(tetsuko);
    walker(r, db, "Kaito Shizuki", &KAITO)?;
    // Krenko and the Goblins
    r.card(db, "Krenko, Mob Boss")?.options = Some(krenko);
    let c = r.card(db, "Goblin Warchief")?;
    c.grant_kw = Some(warchief_haste);
    c.cost = Some(warchief_cost);
    r.card(db, "Goblin Chieftain")?.grant_kw = Some(chieftain_haste);
    r.card(db, "Beetleback Chief")?.etb = Some(beetleback);
    r.card(db, "Siege-Gang Commander")?.etb = Some(siege_gang);
    r.card(db, "Goblin Instigator")?.etb = Some(instigator);
    let c = r.card(db, "Mogg War Marshal")?;
    c.etb = Some(mogg);
    c.self_dies = Some(mogg_dies);
    let c = r.card(db, "Hordeling Outburst")?;
    c.resolve = Some(outburst);
    c.prio = Some(prio_55);
    r.card(db, "Impact Tremors")?.etb = Some(tremors);
    // Purphoros, God of the Forge: rules2's etb hook replaces t4's
    // Skirk Prospector: common's SAC_OUTLET table has its entry
    r.card(db, "Pashalik Mons")?.dies = Some(mons);
    r.card(db, "Goblin Sharpshooter")?.dies = Some(sharpshooter);
    r.card(db, "Goblin Chainwhirler")?.etb = Some(chainwhirler);
    r.card(db, "Goblin Lackey")?.combat_damage = Some(lackey);
    r.card(db, "Goblin Recruiter")?.etb = Some(recruiter);
    r.card(db, "Goblin Ringleader")?.etb = Some(ringleader);
    r.card(db, "Muxus, Goblin Grandee")?.etb = Some(muxus);
    r.card(db, "Goblin Piledriver")?.attack = Some(piledriver);
    r.card(db, "Battle Cry Goblin")?.attack = Some(battle_cry);
    r.card(db, "Krenko, Tin Street Kingpin")?.attack = Some(kingpin);
    let c = r.card(db, "Battle Hymn")?;
    c.resolve = Some(hymn);
    c.prio = Some(prio_0);
    // Rionya, Fire Dancer: rules2's combat_start hook replaces t4's
    let c = r.card(db, "Thornbite Staff")?;
    c.etb = Some(staff);
    *c = c.at_once(Event::Etb);
    walker(r, db, "Chandra, Torch of Defiance", &CHANDRA)?;
    // Valakut Exploration: rules2's landfall and end_step hooks replace t4's
    // Chulane, Aluren and the self-bouncers
    r.card(db, "Chulane, Teller of Tales")?.cast = Some(chulane);
    r.card(db, "Aluren")?.cost = Some(aluren);
    r.card(db, "Shrieking Drake")?.etb = Some(shrieking_drake);
    r.card(db, "Whitemane Lion")?.etb = Some(whitemane);
    r.card(db, "Kor Skyfisher")?.etb = Some(skyfisher);
    r.card(db, "Consecrated Sphinx")?.draw = Some(sphinx);
    r.card(db, "Hullbreaker Horror")?.cast = Some(hullbreaker);
    // Prosper and the Treasure makers
    let c = r.card(db, "Prosper, Tome-Bound")?;
    c.end_step = Some(prosper);
    c.cast = Some(prosper_treasure);
    let c = r.card(db, "Reckless Impulse")?;
    c.resolve = Some(reckless);
    c.prio = Some(prio_45);
    let c = r.card(db, "Mahadi, Emporium Master")?;
    c.end_step = Some(mahadi);
    c.dies = Some(mahadi_count);
    *c = c.at_once(Event::Dies);
    r.card(db, "Ragavan, Nimble Pilferer")?.combat_damage = Some(ragavan);
    let c = r.card(db, "Xorn")?;
    c.token_created = Some(xorn);
    *c = c.at_once(Event::TokenCreated);
    let c = r.card(db, "Reckless Fireweaver")?;
    c.token_created = Some(fireweaver);
    *c = c.enter_trigger(Event::TokenCreated); // "Whenever an artifact you control enters"
    r.card(db, "Dark Confidant")?.upkeep = Some(bob);
    r.card(db, "Tavern Scoundrel")?.options = Some(scoundrel);
    crate::impls::common::aura(r, db, "Sticky Fingers", &STICKY)?;
    r.card(db, "Sticky Fingers")?.combat_damage = Some(sticky);
    walker(r, db, "Ob Nixilis, the Adversary", &OBNIX)?;
    // GAA's control staples
    let c = r.card(db, "Isochron Scepter")?;
    c.etb = Some(scepter_etb);
    c.options = Some(scepter_use);
    c.prio = Some(scepter_prio);
    let c = r.card(db, "Dramatic Reversal")?;
    c.prio = Some(prio_0);
    c.resolve = Some(reversal);
    r.card(db, "Sanguine Bond")?.gain_life = Some(bond);
    r.card(db, "Exquisite Blood")?.lose_life = Some(blood);
    // Heliod, Sun-Crowned
    let c = r.card(db, "Heliod, Sun-Crowned")?;
    c.etb = Some(heliod_etb);
    c.sba = Some(heliod_sba);
    c.grant_kw = Some(heliod_ind);
    c.gain_life = Some(heliod_gain);
    c.options = Some(heliod_options);
    *c = c.at_once(Event::Etb);
    Ok(())
}
