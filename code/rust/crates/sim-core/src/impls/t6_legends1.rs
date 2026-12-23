//! Tier 6 "legends1" batch: Sisay's legends (Derevi, Emiel, Selvala, Agatha's Soul Cauldron, Deadpool, Ioreth,
//! Marvin, Shang-Chi, Tyvar, Loki's Scepter). Cards only: no shared engine code is changed here (what the engine
//! must still learn is in rust/agents/engine-needs-legends1.md). Each card's doc comment says how it is modeled.

use crate::engine::choice::{Slot, Spec, Tgt, TrigChoice};
use crate::engine::mana::{can_pay, pay};
use crate::engine::repl;
use crate::engine::stack::may_target_window;
use crate::engine::stack::{may_window_ask, trigger_window};
use crate::engine::values::colors_of;
use crate::engine::values::{epow, pval, untargetable};
use crate::engine::zones::{die, draw, max_by};
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt, Registry, Src};
use crate::ids::{PermId, PlayerId};
use crate::state::Game;
use crate::tag::Tag;

fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

// ================================================================== Derevi, Empyrial Tactician
/// what untapping the tapped permanent m is worth to p: the mana it makes (a rock, a dork, a land that taps for
/// more than one), or half its power value for another creature
fn untap_gain(g: &Game, p: PlayerId, m: PermId) -> f64 {
    let x = g.perm(m);
    let Some(c) = x.cd else { return 0.0 };
    if !x.tapped || !live(g, m) {
        return 0.0;
    }
    let d = g.db.get(c);
    if let Some(rock) = d.tags.str(Tag::Rock) {
        let a = rock.split_once(':').map_or(rock, |s| s.0);
        return crate::cardcode::dyn_mana_perm(g, p, m).unwrap_or_else(|| a.parse().unwrap_or(1)) as f64;
    }
    if d.tags.str(Tag::Dork).is_some() {
        return crate::cardcode::dyn_mana_perm(g, p, m).unwrap_or(1) as f64;
    }
    if g.is_creature(m) && !x.sick { 0.25 * pval(g, m) } else { 0.0 }
}

/// the tapped land of p that untapping pays the most: (land, mana it makes)
fn untap_land(g: &Game, p: PlayerId) -> Option<(crate::ids::PermId, f64)> {
    g.player(p)
        .lands
        .iter()
        .copied()
        .filter(|&l| g.perm(l).tapped)
        .map(|l| {
            let amt = crate::cardcode::dyn_mana_land(g, p, l)
                .map_or_else(|| g.db.get(g.perm(l).card()).tags.int(Tag::Amt).unwrap_or(1), |n| n as i32);
            (l, amt as f64)
        })
        .fold(None, |b: Option<(crate::ids::PermId, f64)>, x| match b {
            Some(y) if y.1 >= x.1 => Some(y),
            _ => Some(x),
        })
}

/// Derevi's "you may tap or untap target permanent", the target chosen as it goes on the stack and "tap or untap" as
/// it resolves. The AI untaps its tapped mana source (or creature) of the most worth; else, on its own turn, taps the
/// best untapped creature an opponent could block with; else does nothing.
fn derevi_target_window(g: &mut Game, src: PermId, p: PlayerId) -> Res {
    let ai = |g: &Game| {
        let mine: Vec<PermId> = g.player(p).perms.clone();
        let bp = max_by(&mine, |m| untap_gain(g, p, m)).filter(|&m| untap_gain(g, p, m) > 0.0);
        let bl = untap_land(g, p);
        let pv = bp.map_or(0.0, |m| untap_gain(g, p, m));
        let lv = bl.map_or(0.0, |x| x.1);
        if pv > 0.0 && pv >= lv {
            return bp.map(TrigChoice::of_perm);
        }
        if let Some((l, _)) = bl.filter(|x| x.1 > 0.0 && lv > 0.0) {
            return Some(TrigChoice::of_perm(l));
        }
        if g.active != Some(p) {
            return None;
        }
        let cs: Vec<PermId> = g
            .opps(p)
            .flat_map(|q| g.player(q).perms.clone())
            .filter(|&m| live(g, m) && g.is_creature(m) && !g.perm(m).tapped && !untargetable(g, m))
            .collect();
        max_by(&cs, |m| pval(g, m)).filter(|&m| epow(g, m) >= 2).map(TrigChoice::of_perm)
    };
    let cands = |g: &Game| -> Vec<Tgt> {
        let colors = colors_of(g, src);
        let all = g.players.iter().filter(|x| x.alive).flat_map(|x| x.perms.iter().chain(&x.lands).copied());
        all.filter(|&m| crate::engine::values::may_target(g, p, colors, m)).map(Tgt::Perm).collect()
    };
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let slot = Slot::one("Derevi: tap or untap which permanent?", &cands, &legal);
    let what = "tap or untap target permanent";
    let spec = Spec::single(&slot);
    let may = "Derevi: tap or untap it?";
    let Some(m) = may_target_window(g, p, Some(src), what, None, &spec, &ai, may)?.and_then(|c| c.perm(0)) else {
        return Ok(());
    };
    let theirs = g.perm(m).owner != p;
    let tap = match crate::human::is_human(g, p) {
        true => {
            let labels = ["tap".to_string(), "untap".to_string()];
            let prompt = format!("Derevi: tap or untap {}?", g.perm(m).name);
            crate::human::choices::choose_one(g, p, "choose", &prompt, &labels)? == 0
        }
        false => theirs,
    };
    if theirs && !crate::engine::ward::pay_ward(g, p, m)? {
        return Ok(()); // (a ward countered it)
    }
    g.perm_mut(m).tapped = tap;
    crate::glog!(g, "    Derevi {} {}", if tap { "taps" } else { "untaps" }, g.perm(m).name);
    Ok(())
}

/// When Derevi enters: tap or untap target permanent
fn derevi_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m != src || p != owner(g, src) {
        return Ok(());
    }
    derevi_target_window(g, src, p)?;
    Ok(())
}

/// whenever a creature you control deals combat damage to a player: tap or untap target permanent
fn derevi_hit(g: &mut Game, src: Src, p: PlayerId, _a: PermId, d: PlayerId, _dmg: i32) -> Res {
    if p != owner(g, src) || d == p || !live(g, src) {
        return Ok(());
    }
    derevi_target_window(g, src, p)?;
    Ok(())
}

// ================================================================== Emiel the Blessed
/// **Emiel the Blessed**: {3}: blink another creature you control (compiled from the Oracle text). Whenever another
/// creature you control enters, you may pay {G/W} (paid with W, else G) to put a +1/+1 counter on it (two if it is a
/// Unicorn). The AI pays whenever it can spare the mana.
fn emiel_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    // (no `live(src)` test: a triggered ability exists apart from its source, CR 113.7a; `hooked` already left out a source that was
    // gone as the creature entered)
    if m == src || p != owner(g, src) || !live(g, m) || !g.is_creature(m) || owner(g, m) != p {
        return Ok(());
    }
    let col = if can_pay(g, p, 0, "W", false) {
        "W"
    } else if can_pay(g, p, 0, "G", false) {
        "G"
    } else {
        return Ok(());
    };
    // ("you may pay": a person is asked at resolution; for the AI this is `trigger_window`, its value test above)
    let ask = "Emiel the Blessed: pay {G/W} for a +1/+1 counter?";
    if !may_window_ask(g, p, Some(src), "pay {G/W} for a +1/+1 counter", None, ask)? || !pay(g, p, 0, col, false)? {
        return Ok(());
    }
    let n = if crate::engine::values::has_type(g, m, "unicorn") { 2 } else { 1 };
    repl::put_plus(g, m, n);
    crate::glog!(g, "    Emiel puts {} +1/+1 counter(s) on {}", n, g.perm(m).name);
    Ok(())
}

/// creature tokens entered under p's control (a run-now hook): one of Emiel's enters triggers for each, as for any
/// creature entering (`hooks::queue_etb_per_token`)
fn emiel_tokens(g: &mut Game, src: Src, p: PlayerId, toks: &[PermId]) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    let toks: Vec<PermId> = toks.iter().copied().filter(|&t| g.is_creature(t)).collect();
    crate::engine::hooks::queue_etb_per_token(g, src, p, &toks)
}

// ================================================================== Selvala, Heart of the Wilds
/// **Selvala**: whenever another creature enters, its controller may draw a card if its power is greater than each
/// other creature's power. The mana ability ({G}, {T}: X mana of any colours, X the greatest power among your
/// creatures) is the `dork` tag with `dyn_mana_perm` = X - 1: the {G} it costs is netted off.
fn selvala_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m == src || !live(g, src) || !live(g, m) || !g.is_creature(m) {
        return Ok(());
    }
    let pw = epow(g, m);
    let all: Vec<PermId> = std::iter::once(p)
        .chain(g.opps(p))
        .flat_map(|q| g.player(q).perms.clone())
        .filter(|&x| x != m && live(g, x) && g.is_creature(x))
        .collect();
    if all.iter().any(|&x| epow(g, x) >= pw) {
        return Ok(());
    }
    if trigger_window(g, p, Some(src), "draw a card (greatest power)", None)? {
        draw(g, p, 1, false)?;
    }
    Ok(())
}

fn selvala_mana(g: &Game, p: PlayerId, _m: PermId) -> u32 {
    let x =
        g.player(p).perms.iter().filter(|&&y| live(g, y) && g.is_creature(y)).map(|&y| epow(g, y)).max().unwrap_or(0);
    (x - 1).max(0) as u32
}

// ================================================================== Agatha's Soul Cauldron
/// the creature card in an opponent's graveyard worth exiling most: (owner, card)
fn cauldron_pick(g: &Game, p: PlayerId) -> Option<(PlayerId, crate::ids::CardId)> {
    let mut best: Option<(PlayerId, crate::ids::CardId, f64)> = None;
    for q in g.opps(p) {
        for &c in &g.player(q).gy {
            if !g.db.get(c).creature {
                continue;
            }
            let w = crate::engine::tutors::card_worth(g, q, c, true);
            if best.is_none_or(|b| w > b.2) {
                best = Some((q, c, w));
            }
        }
    }
    best.map(|b| (b.0, b.1))
}

/// **Agatha's Soul Cauldron**: {T}: exile target card from a graveyard; when a creature card is exiled this way, put a
/// +1/+1 counter on target creature you control. The AI exiles the best creature card from an opponent's graveyard
/// (denying reanimation and recursion) onto its best creature, in the second main phase or the end-of-turn window.
/// Not modeled: spending mana as any colour on creature abilities, and the exiled creatures' abilities for creatures
/// with +1/+1 counters (see engine-needs-legends1.md).
fn cauldron_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post == Some(false) || !live(g, src) || owner(g, src) != p || g.perm(src).tapped {
        return Ok(vec![]);
    }
    if cauldron_pick(g, p).is_none() || !g.player(p).perms.iter().any(|&m| live(g, m) && g.is_creature(m)) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.0,
        label: "exile a creature card from a graveyard (Cauldron)".into(),
        act: Some(Action::Ability { src, f: cauldron_go, arg: 0 }),
    }])
}

fn cauldron_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src) || owner(g, src) != p || g.perm(src).tapped {
        return Ok(false);
    }
    let Some((q, c)) = cauldron_pick(g, p) else { return Ok(false) };
    let mine: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| live(g, m) && g.is_creature(m)).collect();
    let Some(t) = max_by(&mine, |m| pval(g, m)) else { return Ok(false) };
    g.perm_mut(src).tapped = true;
    g.player_mut(q).gy.retain(|&x| x != c);
    g.player_mut(q).exile.push(c);
    repl::put_plus(g, t, 1);
    crate::glog!(g, "  Agatha's Soul Cauldron exiles {}, +1/+1 counter on {}", g.db.get(c).name, g.perm(t).name);
    Ok(true)
}

// ================================================================== Deadpool, Trading Card
/// **Deadpool, Trading Card**: at the beginning of your upkeep you lose 3 life (compiled from the Oracle text);
/// {3}, sacrifice it: each other player draws a card. The AI sacrifices it only to stop the drain from killing it
/// (life 6 or less) with {3} spare. Not modeled: "as it enters, you may exchange its text box and another creature's"
/// (see engine-needs-legends1.md).
fn deadpool_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post == Some(true) || !live(g, src) || owner(g, src) != p || g.player(p).life > 6 || !can_pay(g, p, 3, "", false)
    {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 4.0,
        label: "sacrifice Deadpool (each other player draws)".into(),
        act: Some(Action::Ability { src, f: deadpool_go, arg: 0 }),
    }])
}

fn deadpool_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src) || owner(g, src) != p || !pay(g, p, 3, "", false)? {
        return Ok(false);
    }
    crate::glog!(g, "  {} sacrifices Deadpool", g.player(p).name);
    die(g, src, "sac")?;
    for q in g.opps(p).collect::<Vec<_>>() {
        draw(g, q, 1, false)?;
    }
    Ok(true)
}

pub fn register(r: &mut Registry, db: &crate::cards::CardDb) -> Result<(), String> {
    let c = r.card(db, "Derevi, Empyrial Tactician")?;
    c.etb = Some(derevi_etb);
    c.combat_damage = Some(derevi_hit);
    let c = r.card(db, "Emiel the Blessed")?;
    c.etb = Some(emiel_etb);
    c.tokens_enter = Some(emiel_tokens);
    *c = c.enter_queues(Event::TokensEnter); // queues the real triggers once per token; blanked as a trigger
    let c = r.card(db, "Selvala, Heart of the Wilds")?;
    c.etb = Some(selvala_etb);
    c.dyn_mana_perm = Some(selvala_mana);
    r.card(db, "Agatha's Soul Cauldron")?.options = Some(cauldron_options);
    r.card(db, "Deadpool, Trading Card")?.options = Some(deadpool_options);
    Ok(())
}
