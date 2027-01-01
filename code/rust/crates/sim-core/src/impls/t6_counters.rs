//! Tier 6 batch `counters`: free and alternative-cost counterspells, redirects and the cards that answer a spell on the
//! stack (rust/agents/archive/t6-batches.md). Cards only: no engine file is touched, so what needs the engine
//! (answering a spell
//! with a card that is not tagged `ctr`, alternative costs, split second, "can't cast" locks) is written here as a
//! plain `pub fn` the engine can call later, and listed in rust/agents/engine-needs-counters.md.
//!
//! - Dizzy Spell: -3/-0 (resolve, and as a defender: `hand_defend`, like Icy Reception) and its Transmute.
//! - Into the Flood Maw: bounce, with the Fish gift when the target is not a creature.
//! - Abeyance: draw a card; the target player gets the engine's `InstSorcAbilities` cast lock.
//! - The alternative costs (`alt_cost_ok` / `pay_alt_cost`): Daze, Flare of Denial, Disrupting Shoal, Misdirection,
//!   Snapback, Commandeer, Mindbreak Trap.
//! - Effects on a spell on the stack, by stack item id: `misdirect`, `commandeer`, `substitute`, `bilbo_bounce`,
//!   `mindbreak_exile`, and Tibalt's Trickery's side effect (`tibalt_after`).

use crate::cards::{CardDb, Colors};
use crate::engine::cast::{cast_card, castable, casts_this_turn, spell_targets};
use crate::engine::cost::Paid;
use crate::engine::mana::{can_pay, can_pay_price, cost_of, pay, pay_price};
use crate::engine::removal::apply_removal;
use crate::engine::stack::{ability_run, cast_window};
use crate::engine::stack::{
    counter_aim, queue_triggers, resolve_counter, stack_mv, trigger_counter_target, trigger_window,
};
use crate::engine::tutors::card_worth;
use crate::engine::values::{epow, pval};
use crate::engine::zones::{Tokens, die, draw, make_tokens, max_by, min_by, sac_worth};
use crate::flow::Res;
use crate::hooks::{Event, Opt, Registry, TrigAct, Trigger};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game, StackItem, StackKind};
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

// ================================================================== alternative costs
/// a blue card (`engine::stack::blue_card`: {U}, {U/P} or a blue hybrid in its cost)
fn is_blue(g: &Game, c: CardId) -> bool {
    crate::engine::stack::blue_card(g, c)
}

/// the blue cards in p's hand other than `card` itself (a pitch cost exiles "a blue card from your hand")
pub fn blue_pitch(g: &Game, p: PlayerId, card: CardId) -> Vec<CardId> {
    g.player(p).hand.iter().copied().filter(|&x| x != card && is_blue(g, x)).collect()
}

/// the Islands p controls (Daze)
pub fn islands(g: &Game, p: PlayerId) -> Vec<PermId> {
    crate::impls::lands::controlled(g, p)
        .filter(|&l| crate::engine::chars::land_types(g, l).has('U')) // layer 4: Leyline of the Guildpact
        .collect()
}

/// the nontoken blue creatures p controls (Flare of Denial's sacrifice)
pub fn flare_fodder(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && !x.token && g.is_creature(m) && x.cd.is_some_and(|c| is_blue(g, c))
        })
        .collect()
}

/// Mindbreak Trap: an opponent of p cast three or more spells this turn
pub fn mindbreak_free(g: &Game, p: PlayerId) -> bool {
    g.opps(p).any(|q| casts_this_turn(g, q) >= 3)
}

/// the blue cards p may pitch to Disrupting Shoal: X is the pitched card's mana value, and under an opposing Void
/// Winnower the Shoal's own (X + 2) must stay odd
fn shoal_blues(g: &Game, p: PlayerId, shoal: CardId) -> Vec<CardId> {
    let ok = |c: &CardId| crate::impls::t45_chulane_kinnan::winnower_x_ok(g, p, shoal, g.db.get(*c).cmc as i32);
    blue_pitch(g, p, shoal).into_iter().filter(ok).collect()
}

/// Disrupting Shoal: the blue card in p's hand (other than the Shoal) whose mana value is `x`, the least useful one
pub fn shoal_pitch(g: &Game, p: PlayerId, shoal: CardId, x: u32) -> Option<CardId> {
    let cs: Vec<CardId> = shoal_blues(g, p, shoal).into_iter().filter(|&c| g.db.get(c).cmc == x).collect();
    min_by(&cs, |c| card_worth(g, p, c, false))
}

/// the blue card a person pitches to Disrupting Shoal against a spell of mana value `mv` (None: they cancelled). Not
/// asked when the only one they hold counters it
fn shoal_choice(g: &Game, p: PlayerId, shoal: CardId, mv: u32) -> Res<Option<CardId>> {
    let cs = shoal_blues(g, p, shoal);
    if let [c] = cs[..]
        && g.db.get(c).cmc == mv
    {
        return Ok(Some(c));
    }
    let labels: Vec<String> = cs.iter().map(|&c| format!("{} (X = {})", g.db.get(c).name, g.db.get(c).cmc)).collect();
    let prompt = format!("Disrupting Shoal: exile which blue card from your hand? (the spell's mana value is {mv})");
    let k = crate::human::choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)?;
    Ok(k.map(|k| cs[k]))
}

/// Disrupting Shoal resolves: the spell is countered only if its mana value is X (X is the pitched card's value, or
/// what was paid when it is cast for {X}{U}{U})
pub fn shoal_counters(g: &Game, spell: CardId, x: u32) -> bool {
    stack_mv(g, spell) == x
}

/// can p cast `card` for its alternative cost now? `spell` is the spell it answers (Disrupting Shoal needs its mana
/// value; the others ignore it). The card's own mana cost is not looked at.
pub fn alt_cost_ok(g: &Game, p: PlayerId, card: CardId, spell: Option<CardId>) -> bool {
    match cname(g, card) {
        "Daze" => !islands(g, p).is_empty(),
        "Flare of Denial" => !flare_fodder(g, p).is_empty(),
        "Misdirection" | "Snapback" => !blue_pitch(g, p, card).is_empty(),
        "Commandeer" => blue_pitch(g, p, card).len() >= 2,
        // a person may pitch any blue card (X is its mana value, so it may counter nothing); the AI only one that counters
        "Disrupting Shoal" => spell.is_some_and(|s| {
            if crate::human::is_human(g, p) {
                !shoal_blues(g, p, card).is_empty()
            } else {
                shoal_pitch(g, p, card, stack_mv(g, s)).is_some()
            }
        }),
        "Mindbreak Trap" => mindbreak_free(g, p),
        _ => false,
    }
}

fn exile_from_hand(g: &mut Game, p: PlayerId, c: CardId) {
    let pl = g.player_mut(p);
    remove_card(&mut pl.hand, c);
    pl.exile.push(c);
}

/// pay `card`'s alternative cost (see `alt_cost_ok`): the AI gives up the least useful card. False (nothing paid) if
/// it cannot be paid.
pub fn pay_alt_cost(g: &mut Game, p: PlayerId, card: CardId, spell: Option<CardId>) -> Res<Paid> {
    if !alt_cost_ok(g, p, card, spell) {
        return Ok(Paid(false));
    }
    match cname(g, card) {
        "Daze" => {
            // return an Island you control to its owner's hand: an untapped one is kept for mana if there is a choice
            let is = islands(g, p);
            let mut l = min_by(&is, |l| if g.perm(l).tapped { 0.0 } else { 1.0 }).unwrap();
            if crate::human::is_human(g, p) && is.len() > 1 {
                let labels: Vec<String> = is
                    .iter()
                    .map(|&l| format!("{}{}", g.perm(l).name, if g.perm(l).tapped { " (tapped)" } else { "" }))
                    .collect();
                let prompt = "Daze: return which Island to your hand?";
                l = is[crate::human::choices::choose_one(g, p, "target", prompt, &labels)?];
            }
            crate::impls::lands::unanimate(g, p, l);
            crate::engine::turn::remove_land(g, p, l, Some(crate::engine::zones::Zone::Hand));
        }
        "Flare of Denial" => {
            let fodder = flare_fodder(g, p);
            let mut m = min_by(&fodder, |m| sac_worth(g, m)).unwrap();
            if crate::human::is_human(g, p) && fodder.len() > 1 {
                let labels: Vec<String> = fodder.iter().map(|&m| g.perm(m).name.to_string()).collect();
                let prompt = "Flare of Denial: sacrifice which creature?";
                m = fodder[crate::human::choices::choose_one(g, p, "target", prompt, &labels)?];
            }
            crate::glog!(g, "    {} sacrifices {}", pname(g, p), g.perm(m).name);
            die(g, m, "sac")?;
        }
        "Misdirection" | "Snapback" => {
            let b = blue_pitch(g, p, card);
            let x = min_by(&b, |c| card_worth(g, p, c, false)).unwrap();
            exile_from_hand(g, p, x);
        }
        "Commandeer" => {
            let mut b = blue_pitch(g, p, card);
            for _ in 0..2 {
                let x = min_by(&b, |c| card_worth(g, p, c, false)).unwrap();
                remove_card(&mut b, x);
                exile_from_hand(g, p, x);
            }
        }
        "Disrupting Shoal" => {
            let x = stack_mv(g, spell.unwrap());
            let c = if crate::human::is_human(g, p) {
                let Some(c) = shoal_choice(g, p, card, x)? else { return Ok(Paid(false)) };
                // X is the pitched card's mana value: handed to the cast being paid for (`stack::aimed_at` scopes it)
                if g.aimed.is_some() {
                    g.aim_x = Some(g.db.get(c).cmc as i32);
                }
                c
            } else {
                shoal_pitch(g, p, card, x).unwrap()
            };
            exile_from_hand(g, p, c);
        }
        _ => {} // Mindbreak Trap: {0}
    }
    Ok(Paid(true))
}

/// cards' worth of value the alternative cost gives up (the AI's price, 1.5 threshold points per card; see
/// `engine::altcost`): a pitched card is a card, Daze's Island is replayed (a land drop), Mindbreak Trap's free mode is free
pub fn alt_lost(g: &Game, _p: PlayerId, card: CardId, _spell: Option<CardId>) -> f64 {
    match cname(g, card) {
        "Daze" => 0.4,
        "Commandeer" => 2.0,
        "Mindbreak Trap" => 0.0,
        _ => 1.0,
    }
}

/// the alternative-cost slot of the cards above (read through `engine::altcost`)
pub const ALT_COST: crate::hooks::AltCost =
    crate::hooks::AltCost { mana: None, ok: alt_cost_ok, pay: pay_alt_cost, lost: alt_lost };

// ================================================================== effects on a spell on the stack
fn stack_index(g: &Game, id: u32) -> Option<usize> {
    g.stack.iter().position(|x| x.id == id)
}

/// Misdirection: change the target of the spell (stack item `id`) if it has a single target. A spell aimed at one of
/// q's permanents or at q goes to a permanent of the spell's own controller (the best one it may target), or to its
/// controller; a counterspell aimed at q's spell goes to another spell. True if the target changed.
pub fn misdirect(g: &mut Game, q: PlayerId, id: u32) -> Res<bool> {
    let Some(i) = stack_index(g, id) else { return Ok(false) };
    let it = g.stack[i].clone();
    if it.kind != StackKind::Spell || !crate::human::redirect::single_target(g, &it) {
        return Ok(false); // no target, or several
    }
    let caster = it.controller;
    let c = it.card.unwrap();
    if let Some(aim) = it.ctx.counter {
        if !g.stack.iter().any(|x| x.id == aim && x.controller == q) {
            return Ok(false);
        }
        let Some(n) = other_counter_target(g, q, &it, aim) else { return Ok(false) };
        crate::glog!(g, "    {} redirects {}", pname(g, q), cname(g, c));
        g.stack[i].ctx.counter = Some(n);
        return Ok(true);
    }
    if let Some(t) = it.ctx.target {
        if g.perm(t).owner != q {
            return Ok(false); // not aimed at us: leave it
        }
        let alt = other_permanent_targets(g, &it, t);
        let Some(n) = max_by(&alt, |x| pval(g, x)) else { return Ok(false) };
        crate::glog!(g, "    {} redirects {} to {}", pname(g, q), cname(g, c), g.perm(n).name);
        crate::human::redirect::move_single(g, id, crate::human::Target::Perm(n));
        return Ok(true);
    }
    let Some(f) = it.ctx.face else { return Ok(false) };
    if f != q || !g.player(caster).alive {
        return Ok(false);
    }
    crate::glog!(g, "    {} redirects {} to {}", pname(g, q), cname(g, c), pname(g, caster));
    crate::human::redirect::move_single(g, id, crate::human::Target::Player(caster));
    Ok(true)
}

/// the spell controller's own permanents that spell `it`, now aimed at t, could be aimed at instead
fn other_permanent_targets(g: &Game, it: &StackItem, t: PermId) -> Vec<PermId> {
    let Some(c) = it.card else { return vec![] };
    let (caster, d) = (it.controller, g.db.get(c));
    let creature_only = matches!(d.tags.str(crate::tag::Tag::Tgt), Some("c" | "c1"))
        || d.tags.str(crate::tag::Tag::Rem).is_some_and(|r| r.starts_with("dmg"));
    // what the card may target at all, where the rules of its targets are known
    let known = crate::human::legal::spell_targets(g, caster, c);
    g.player(caster)
        .perms
        .iter()
        .copied()
        .filter(|&x| x != t && crate::engine::values::may_target(g, caster, d.colors, x))
        .filter(|&x| crate::engine::removal::keeps_mode(g, c, t, x))
        .filter(|&x| match &known {
            Some(all) => all.contains(&crate::human::Target::Perm(x)),
            None => !creature_only || g.is_creature(x),
        })
        .collect()
}

/// the spell a counterspell `it`, now aimed at q's spell `aim`, can be turned on instead: the most important one not
/// q's own
fn other_counter_target(g: &Game, q: PlayerId, it: &StackItem, aim: u32) -> Option<u32> {
    let ctr = it.card?;
    g.stack
        .iter()
        .filter(|x| {
            x.id != it.id
                && x.id != aim
                && x.kind == StackKind::Spell
                && x.controller != q
                && !x.countered
                && crate::engine::stack::counter_ok_item(g, it.controller, ctr, x)
                && crate::engine::stack::counterable(g, x)
        })
        .max_by(|a, b| a.imp.total_cmp(&b.imp))
        .map(|x| x.id)
}

/// The AI q with Misdirection answers a counterspell (stack item `id`) aimed at q's important spell: it changes the
/// counterspell's target to another opponent's spell it can counter (the most valuable), or to Misdirection itself,
/// which has left the stack by then, so the counterspell does nothing. True if Misdirection was cast.
pub fn misdirect_counter(g: &mut Game, q: PlayerId, id: u32) -> Res<bool> {
    let Some(mis) = g.player(q).hand.iter().copied().find(|&c| cname(g, c) == "Misdirection") else {
        return Ok(false);
    };
    if g.humans.get(q).is_some() || crate::engine::values::silenced(g, q) {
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
    let other = other_counter_target(g, q, &it, aim);
    // (no other spell: the counterspell must be able to target Misdirection itself)
    if other.is_none() && !crate::engine::stack::counter_ok_by(g, it.controller, ctr, mis) {
        return Ok(false);
    }
    if !pay_response(g, q, mis, ctr, true)? {
        return Ok(false);
    }
    let to = other.and_then(|n| g.stack.iter().find(|x| x.id == n)).map_or("Misdirection".into(), |x| x.name.clone());
    crate::glog!(g, "    Misdirection: {} now targets {to}", cname(g, ctr));
    if let Some(x) = g.stack.iter_mut().find(|x| x.id == id) {
        x.ctx.counter = Some(other.unwrap_or(0));
    }
    Ok(true)
}

/// Commandeer: gain control of the noncreature spell (stack item `id`); its permanent enters, or its effect happens,
/// under q's control. The card still returns to its owner's zones (`ctx.owner`). True if control changed.
pub fn commandeer(g: &mut Game, q: PlayerId, id: u32) -> Res<bool> {
    let Some(i) = stack_index(g, id) else { return Ok(false) };
    let it = &g.stack[i];
    let Some(c) = it.card.filter(|_| it.kind == StackKind::Spell && it.controller != q) else { return Ok(false) };
    if g.db.get(c).creature {
        return Ok(false);
    }
    let old = it.controller;
    crate::glog!(g, "    {} gains control of {}", pname(g, q), cname(g, c));
    let it = &mut g.stack[i];
    it.ctx.owner.get_or_insert(old);
    it.controller = q;
    retake(g, q, i, c)?;
    Ok(true)
}

/// The AI q has taken the spell at stack index i: the spell keeps its choices (modes, X, kicks, division), and "you may
/// choose new targets" gives each of its targets the best q has for it (CR 115.7d), the old one where q has none
fn retake(g: &mut Game, q: PlayerId, i: usize, c: CardId) -> Res {
    let had = g.stack[i].ctx.clone();
    let mut fresh = spell_targets(g, q, c, Some(&had));
    // (a card whose tags name no target is aimed by its own code: it keeps the old one, which is legal)
    if fresh.target.is_none() && fresh.face.is_none() {
        (fresh.target, fresh.face) = (had.target, had.face);
    }
    g.stack[i].ctx = fresh;
    aim_coded(g, q, i, c);
    own_gy_targets(g, q, i, c)
}

/// the new controller q of the spell at stack index i chooses its targets in "their" graveyard
fn own_gy_targets(g: &mut Game, q: PlayerId, i: usize, c: CardId) -> Res {
    let mut ctx = g.stack[i].ctx.clone();
    crate::human::redirect::own_gy_targets(g, q, q, c, &mut ctx)?;
    g.stack[i].ctx = ctx;
    Ok(())
}

/// the AI q's new target for the card-coded spell it took (stack index i): the best of its own for one that helps, of an
/// opponent's for one that harms; with none it keeps the old one
fn aim_coded(g: &mut Game, q: PlayerId, i: usize, c: CardId) {
    // "Return target creature card from your graveyard": q's best one
    if g.stack[i].ctx.rean_target.is_some() && &*g.db.get(c).name == "Dread Return" {
        let gy = &g.player(q).gy;
        let mine = gy.iter().copied().filter(|&x| g.db.get(x).creature);
        if let Some(x) = max_by(&mine.collect::<Vec<_>>(), |x| crate::engine::tutors::card_worth(g, q, x, true)) {
            let ctx = &mut g.stack[i].ctx;
            (ctx.rean_target, ctx.rean_src) = (Some(x), Some(q));
        }
        return;
    }
    // (its targets are recorded by clause: `spell_targets` has chosen them)
    if !g.stack[i].ctx.slots.is_empty() {
        return;
    }
    let Some((legal, helps)) = crate::engine::stack::coded_targets(g, q, c, &g.stack[i].ctx) else { return };
    // a spell with several targets (Twinflame, Clever Concealment): as many of the best for q
    let ctx = &g.stack[i].ctx;
    if ctx.target.is_none() && ctx.face.is_none() {
        let mut own: Vec<PermId> = legal
            .iter()
            .filter_map(|&t| match t {
                crate::human::Target::Perm(m) if g.player(q).perms.contains(&m) == helps => Some(m),
                _ => None,
            })
            .collect();
        own.sort_by(|&a, &b| pval(g, b).total_cmp(&pval(g, a)));
        own.truncate(ctx.perms.len());
        if !own.is_empty() {
            g.stack[i].ctx.perms = own;
        }
        return;
    }
    let perm = legal
        .iter()
        .filter_map(|&t| match t {
            crate::human::Target::Perm(m) if g.player(q).perms.contains(&m) == helps => Some(m),
            _ => None,
        })
        .max_by(|&a, &b| pval(g, a).total_cmp(&pval(g, b)));
    let player = legal
        .iter()
        .filter_map(|&t| match t {
            crate::human::Target::Player(x) if (x == q) == helps => Some(x),
            _ => None,
        })
        .min_by_key(|&x| g.player(x).life);
    let ctx = &mut g.stack[i].ctx;
    if let Some(m) = perm {
        let old = ctx.target;
        ctx.perms.iter_mut().filter(|x| Some(**x) == old).for_each(|x| *x = m);
        (ctx.target, ctx.face) = (Some(m), None);
    } else if let Some(x) = player {
        (ctx.target, ctx.face) = (None, Some(x));
    }
}

/// The AI q's Siren Stormtamer ({U}, sacrifice it: counter target spell or ability that targets q or a creature of
/// q's), used on stack item `id` when it saves a creature worth at least the Stormtamer, or q from a heavy hit
pub fn stormtamer_respond(g: &mut Game, q: PlayerId, id: u32) -> Res<bool> {
    use crate::human::abilities::{STORMTAMER, stormtamer_ability, stormtamer_targets};
    let Some(m) = g.player(q).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        !x.phased && !x.neutered && x.cd.is_some_and(|c| &*g.db.get(c).name == STORMTAMER)
    }) else {
        return Ok(false);
    };
    if g.humans.get(q).is_some() || !stormtamer_targets(g, q).contains(&id) {
        return Ok(false);
    }
    let Some(it) = g.stack.iter().find(|x| x.id == id) else { return Ok(false) };
    if it.kind == StackKind::Spell && !crate::engine::stack::counterable(g, it) {
        return Ok(false);
    }
    let mine = |x: &PermId| g.player(q).perms.contains(x) && g.is_creature(*x);
    let saves = it.ctx.target.iter().chain(it.ctx.perms.iter()).filter(|&x| mine(x)).any(|&x| pval(g, x) >= pval(g, m));
    let at_q = (it.ctx.face == Some(q) || it.ctx.faces.contains(&q)) && it.imp >= 6.0;
    let (imp, card, what) = (it.imp, g.perm(m).cd.unwrap(), it.name.clone());
    if !(saves || at_q)
        || crate::engine::stack::value_seen_by(g, q, it) <= 0.0
        || crate::cardcode::ability_locked(g, m, q)
        || !can_pay(g, q, 0, "U", false)
        || !pay(g, q, 0, "U", false)?.ok()
    {
        return Ok(false);
    }
    crate::glog!(g, "    {} sacrifices {STORMTAMER} against {what}", pname(g, q));
    die(g, m, "sac")?;
    stormtamer_ability(g, q, card, id, imp)?;
    Ok(true)
}

/// Mystic Snake and Spellstutter Sprite: when it enters, counter target spell (the Sprite: with mana value up to the
/// Faeries its controller has)
fn counter_etb(g: &mut Game, src: PermId, _p: PlayerId, m: PermId) -> Res {
    let x = g.perm(src);
    let (true, Some(c), o) = (m == src && x.on_bf, x.cd, x.owner) else { return Ok(()) };
    let Some(id) = trigger_counter_target(g, o, c, counter_aim(g, m))? else { return Ok(()) };
    if trigger_window(g, o, Some(src), "counter", Some(6.0))? {
        resolve_counter(g, o, c, id)?;
    }
    Ok(())
}

/// Hope-Ender Coatl: "when you cast this spell, counter target spell an opponent controls unless they pay {1}", a
/// trigger of its own. Its target is chosen as it goes on the stack (CR 603.3d): the one the cast meant (`Ctx::aim`), or a
/// person's pick; with no spell to target it is not put there
fn coatl_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let meant = g.cur_cast.as_ref().filter(|x| x.0 == c).and_then(|x| x.1.aim);
    let Some(aim) = trigger_counter_target(g, p, c, meant)? else { return Ok(()) };
    let act = TrigAct::CastCounter { p, c, aim };
    let t = Trigger {
        name: Some(crate::sym::intern("counter")),
        known: true,
        imp: Some(6.0),
        ..Trigger::new(p, None, act)
    };
    queue_triggers(g, vec![t])
}

/// Commandeer resolving as an ordinary spell (`cast::cast_card` with `ctx.counter` = the spell it takes)
fn commandeer_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    if let Some(id) = ctx.counter {
        commandeer(g, p, id)?;
    }
    Ok("gy")
}

/// Sudden Substitution: exchange control of the noncreature spell (stack item `id`) and creature m; the spell's old
/// controller then chooses new targets for it. True if both changed hands.
pub fn substitute(g: &mut Game, id: u32, m: PermId) -> Res<bool> {
    let Some(i) = stack_index(g, id) else { return Ok(false) };
    let it = &g.stack[i];
    let Some(c) = it.card.filter(|_| it.kind == StackKind::Spell) else { return Ok(false) };
    if g.db.get(c).creature || !g.perm(m).on_bf || !g.is_creature(m) || g.perm(m).owner == it.controller {
        return Ok(false);
    }
    let (sp, cp) = (it.controller, g.perm(m).owner);
    crate::glog!(g, "    {} exchanges {} and {}", pname(g, sp), cname(g, c), g.perm(m).name);
    if !crate::engine::control::steal(g, sp, m, crate::engine::control::Duration::Permanent)? {
        return Ok(false); // (a ward on it countered the spell)
    }
    let it = &mut g.stack[i];
    it.ctx.owner.get_or_insert(sp);
    it.controller = cp;
    retake(g, cp, i, c)?;
    Ok(true)
}

/// Bilbo's Gambit: return the spell (stack item `id`) to its owner's hand. With the gift promised an opponent gets a
/// Treasure first and nobody can cast spells this turn (a player cast lock on everyone). True if the spell was returned.
pub fn bilbo_bounce(g: &mut Game, q: PlayerId, id: u32, gift: bool) -> Res<bool> {
    let Some(i) = stack_index(g, id) else { return Ok(false) };
    let it = &g.stack[i];
    let Some(c) = it.card.filter(|_| it.kind == StackKind::Spell && !it.countered) else { return Ok(false) };
    let owner = it.ctx.owner.unwrap_or(it.controller);
    let copy = it.zone == "copy";
    if gift {
        // the gift: a Treasure for the opponent least able to use it
        if let Some(o) = min_by(&g.opps(q).collect::<Vec<_>>(), |o| g.player(o).perms.len() as f64) {
            crate::engine::zones::add_treasure(g, o, 1)?;
        }
        for a in g.players.iter().filter(|x| x.alive).map(|x| x.id).collect::<Vec<_>>() {
            crate::engine::cast::lock_this_turn(g, a, crate::state::LockKind::AllSpells); // nobody can cast spells this turn
        }
    }
    crate::glog!(g, "    {} returns {} to its owner's hand", pname(g, q), cname(g, c));
    let it = &mut g.stack[i];
    it.countered = true;
    it.countered_by = None;
    if !copy {
        let card = crate::impls::faces::real(g, c);
        g.player_mut(owner).hand.push(card); // (a copy just ceases to exist)
    }
    Ok(true)
}

/// Mindbreak Trap exiles the spell `id` on the stack
fn trap_exile_item(g: &mut Game, q: PlayerId, id: u32) {
    let i = stack_index(g, id).unwrap();
    let c = g.stack[i].card.unwrap();
    crate::glog!(g, "    {} exiles {} with Mindbreak Trap", pname(g, q), cname(g, c));
    g.stack[i].countered = true;
    g.stack[i].ctx.exile_after = true;
    g.stack[i].countered_by = g.db.id("Mindbreak Trap");
}

/// Mindbreak Trap: exile any number of target spells; the AI exiles every spell on the stack that is not its own.
/// Returns how many it exiled.
pub fn mindbreak_exile(g: &mut Game, q: PlayerId) -> Res<usize> {
    let ids: Vec<u32> = g
        .stack
        .iter()
        .filter(|x| {
            x.kind == StackKind::Spell
                && x.controller != q
                && !x.countered
                && x.card.is_some()
                && crate::engine::stack::trap_exilable(g, x)
        })
        .map(|x| x.id)
        .collect();
    for &id in &ids {
        trap_exile_item(g, q, id);
    }
    Ok(ids.len())
}

/// Mindbreak Trap cast by a person: the spells they chose besides its first target (`also`: their stack items),
/// whoever controls them, in the order chosen. A chosen spell that has left the stack or been countered meanwhile is
/// skipped. Returns how many it exiled.
pub fn mindbreak_exile_chosen(g: &mut Game, q: PlayerId, also: &[u32]) -> Res<usize> {
    let mut n = 0;
    for &id in also {
        if g.stack.iter().any(|x| x.id == id && !x.countered && crate::engine::stack::trap_exilable(g, x)) {
            trap_exile_item(g, q, id);
            n += 1;
        }
    }
    Ok(n)
}

// ================================================================== Tibalt's Trickery
/// Tibalt's Trickery's side effect, after it countered `spell` of p's (q cast it): choose 1, 2 or 3 at random; p mills
/// that many, then exiles cards from the top until a nonland card with a different name than the spell, and may cast
/// it free (the AI does unless it is a counterspell it would rather keep); the exiled cards go to the bottom in a
/// random order. Returns the card p cast, if any.
pub fn tibalt_after(g: &mut Game, q: PlayerId, p: PlayerId, spell: CardId) -> Res<Option<CardId>> {
    let n = *g.rng.choice(&[1usize, 2, 3]).unwrap();
    crate::engine::zones::mill(g, p, n)?;
    let mut seen = vec![];
    let mut hit = None;
    while let Some(x) = g.player_mut(p).library.pop() {
        let d = g.db.get(x);
        if !d.land && d.name != g.db.get(spell).name {
            hit = Some(x);
            break;
        }
        seen.push(x);
    }
    let mut cast = None;
    if let Some(h) = hit {
        let can = castable(g, p, h, "exile")
            && !g.db.get(h).tag(crate::tag::Tag::Ctr)
            && !crate::engine::cast::ai_wastes_free_cast(g, p, h);
        let want = can
            && (!crate::human::is_human(g, p) || {
                let prompt = format!("Tibalt's Trickery: cast {} without paying its mana cost?", cname(g, h));
                crate::human::choices::yes_no(g, p, &prompt)?
            });
        let mut ctx = if !want {
            Ctx::default()
        } else if crate::human::is_human(g, p) {
            crate::human::choices::copy_targets(g, p, h, &spell_targets(g, p, h, None))?
        } else {
            spell_targets(g, p, h, None)
        };
        if want
            && crate::engine::cast::will_cast(g, p, h, "lib", "exile", &mut ctx)?
            // a cost increase is still paid (CR 601.2f, 118.9d)
            && crate::engine::cast::pay_free_resolving(g, p, h, "exile")?.ok()
        {
            crate::glog!(g, "    Tibalt's Trickery ({}): {} casts {} free", pname(g, q), pname(g, p), cname(g, h));
            cast_card(g, p, h, "lib", ctx)?;
            cast = Some(h);
        } else {
            seen.push(h);
        }
    }
    g.rng.shuffle(&mut seen);
    let lib = &mut g.player_mut(p).library;
    let rest = std::mem::replace(lib, seen);
    lib.extend(rest);
    Ok(cast)
}

// ================================================================== Dizzy Spell
/// Dizzy Spell: target creature gets -3/-0 until end of turn
fn dizzy_resolve(g: &mut Game, _p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    if let Some(t) = ctx.target.filter(|&t| g.perm(t).on_bf && g.is_creature(t)) {
        super::common::eot(g, t, -3, 0);
    }
    Ok("gy")
}

/// Dizzy Spell as the defender (like Icy Reception): -3/-0 on the attacker whose damage matters most
fn dizzy_defend(
    g: &mut Game,
    c: CardId,
    d: PlayerId,
    _p: PlayerId,
    atk: &mut Vec<PermId>,
    assign: &mut Vec<(PermId, PermId)>,
) -> Res {
    if !g.player(d).hand.contains(&c) || !castable(g, d, c, "hand") {
        return Ok(());
    }
    let (gn, pips) = cost_of(g, d, c).parts();
    if !can_pay_price(g, d, c, gn, &pips, false) {
        return Ok(());
    }
    let open: Vec<PermId> = atk
        .iter()
        .copied()
        .filter(|&a| g.perm(a).on_bf && g.perm(a).owner != d && !assign.iter().any(|x| x.0 == a))
        .collect();
    let dmg = crate::engine::combat::dealt_by(g, &open, d);
    let Some(big) = max_by(&open, |a| epow(g, a) as f64) else { return Ok(()) };
    let saved = epow(g, big).clamp(0, 3);
    let life = g.player(d).life;
    let by = g.perm(big).owner;
    let kills = |n: i32| crate::engine::life::amount_kills(g, Some(by), d, n);
    let stopped = crate::engine::damage::amount(g, Some(by), Some(big), d, saved);
    let worth = (kills(dmg) && !kills(dmg.saturating_sub(stopped))) || (saved >= 3 && dmg.saturating_mul(3) >= life);
    if !worth {
        return Ok(());
    }
    if !pay_price(g, d, c, gn, &pips, false)? {
        return Ok(());
    }
    remove_card(&mut g.player_mut(d).hand, c);
    crate::glog!(g, "  {} casts Dizzy Spell: {} gets -3/-0", pname(g, d), g.perm(big).name);
    let aimed = Ctx { target: Some(big), ..Ctx::default() };
    let Some((who, now)) = cast_window(g, d, c, "hand", aimed, 4.0, vec![])? else { return Ok(()) };
    if let Some(big) = crate::engine::stack::still_aimed(g, who, d, c, &now)
        && g.perm(big).on_bf
    {
        super::common::eot(g, big, -3, 0);
    }
    g.player_mut(d).gy.push(c);
    Ok(())
}

/// Transmute {1}{U}{U} (sorcery speed, from the hand): discard Dizzy Spell, search for a card with mana value 1
fn dizzy_transmute_opts(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || g.active != Some(p) || !g.player(p).hand.contains(&c) || !can_pay(g, p, 1, "UU", false) {
        return Ok(vec![]);
    }
    let has_target = g.player(p).library.iter().any(|&x| g.db.get(x).cmc == g.db.get(c).cmc && !g.db.get(x).land);
    // the AI wants a find; a person may transmute for nothing
    if !has_target && !crate::human::is_human(g, p) {
        return Ok(vec![]);
    }
    Ok(vec![Opt::uses(
        2.5,
        "Dizzy Spell: transmute".into(),
        crate::hooks::CardUse::SorceryAbility,
        dizzy_transmute_go,
        c.0 as i64,
    )])
}

fn dizzy_transmute_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !can_pay(g, p, 1, "UU", false) {
        return Ok(false);
    }
    if !pay(g, p, 1, "UU", false)?.checked() {
        return Ok(false);
    }
    crate::engine::zones::discard_cards(g, p, &[c])?; // the discard is a cost
    let mv = g.db.get(c).cmc;
    crate::glog!(g, "  {} transmutes Dizzy Spell", pname(g, p));
    // an activated ability: it goes on the stack, and the search happens as it resolves
    let imp = super::t6_blue::transmute_imp(g, p);
    ability_run(g, p, None, Some(c), "transmute", imp, None, |g| {
        let pred = move |g: &Game, x: CardId| g.db.get(x).cmc == mv;
        super::t1::tutor_named(g, p, &pred, 1, "hand", "Dizzy Spell")?;
        Ok(())
    })?;
    Ok(true)
}

// ================================================================== Into the Flood Maw
/// Into the Flood Maw: return target creature an opponent controls to its owner's hand; if the gift was promised
/// (the AI promises it when the target is not a creature), instead return target nonland permanent an opponent
/// controls, and an opponent first creates a tapped 1/1 blue Fish.
fn maw_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let Some(t) = ctx.target.filter(|&t| g.perm(t).on_bf && g.perm(t).owner != p) else { return Ok("gy") };
    let gift = !g.is_creature(t);
    if gift {
        // the opponent who gets the Fish: not the target's controller if another opponent has the choice
        let owner = g.perm(t).owner;
        let others: Vec<PlayerId> = g.opps(p).filter(|&o| o != owner).collect();
        let pool = if others.is_empty() { vec![owner] } else { others };
        if let Some(o) = crate::engine::life::lowest_face(g, &pool) {
            let spec = Tokens { color: Some(Colors::from_letters("U")), types: vec!["fish"], ..Tokens::new(1, 1) };
            for f in make_tokens(g, o, spec)? {
                g.perm_mut(f).tapped = true;
            }
            crate::glog!(g, "    {} gifts {} a tapped Fish", pname(g, p), pname(g, o));
        }
    }
    if g.perm(t).on_bf {
        apply_removal(g, Some(p), t, "bounce", Some(c))?;
    }
    Ok("gy")
}

// ================================================================== Abeyance
/// Abeyance: target player (the opponent with the most cards in hand) can't cast instants or sorceries or activate
/// non-mana abilities this turn; draw a card
fn abeyance_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let opps = crate::engine::choice::target_opps(g, p);
    let target = match ctx.face {
        Some(f) => Some(f).filter(|&f| g.player(f).alive), // "target player": whoever it names
        None => max_by(&opps, |o| g.player(o).hand.len() as f64),
    };
    if let Some(t) = target {
        crate::engine::cast::lock_this_turn(g, t, crate::state::LockKind::InstSorcAbilities);
        crate::glog!(g, "    {} can't cast instants or sorceries this turn (Abeyance)", pname(g, t));
    }
    draw(g, p, 1, false)?;
    Ok("gy")
}

// ================================================================== the AI answers a spell with a non-counter
/// the cards `stack_response` casts at a spell on the stack (`engine::stack::ai_respond` checks the hand for them)
pub const STACK_RESPONSES: [&str; 5] = [
    "Misdirection",
    "Commandeer",
    "Sudden Substitution",
    "Imp's Mischief",
    crate::impls::t45_yuriko::SPECIMEN, // Tiers 4/5 (yuriko)
];

/// q pays for `card`, a response to the spell on the stack: its mana cost, or its alternative cost when the mana is
/// short and `alt_ok` (the AI gives up cards only for something that matters). The cast counts (cast triggers) and the
/// spell gets its window and the card goes to the graveyard. False if q can't (nothing paid), or if the response does
/// not resolve for q (countered, or taken).
pub(crate) fn pay_response(g: &mut Game, q: PlayerId, card: CardId, spell: CardId, alt_ok: bool) -> Res<bool> {
    if !g.player(q).hand.contains(&card) || !castable(g, q, card, "hand") {
        return Ok(false);
    }
    let (gn, pips) = cost_of(g, q, card).parts();
    if can_pay_price(g, q, card, gn, &pips, false) {
        if !pay_price(g, q, card, gn, &pips, false)? {
            return Ok(false);
        }
    } else if !(alt_ok && crate::engine::altcost::pay_alt(g, q, card, Some(spell))?.ok()) {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(q).hand, card);
    let pl = g.player_mut(q);
    pl.spells_this_turn += 1;
    pl.cast_names.insert(card);
    pl.stat("spells_cast", 1);
    g.stack_pushes += 1; // the exchange of responses goes another round (`stack::priority`)
    let Some((who, now)) = crate::engine::stack::cast_window(g, q, card, "hand", Ctx::default(), 6.0, vec![])? else {
        return Ok(false);
    };
    if who != q {
        crate::engine::cast::resolve(g, who, card, &now, crate::sym::intern("copy"))?;
    }
    g.player_mut(q).gy.push(card);
    Ok(who == q)
}

/// q (with priority) answers the opponent's spell on the stack (item `id`, cast by `cast_card`) with Misdirection
/// (a spell aimed at q's key permanent goes to one of the caster's own), Commandeer (a good noncreature spell, or one
/// aimed at q, becomes q's) or Sudden Substitution (the same, for q's least valuable creature). True if q cast one.
pub fn stack_response(g: &mut Game, q: PlayerId, id: u32) -> Res<bool> {
    let Some(i) = stack_index(g, id) else { return Ok(false) };
    let it = g.stack[i].clone();
    let Some(spell) = it.card.filter(|_| {
        it.kind == StackKind::Spell
            && it.generic
            && !it.countered
            && it.controller != q
            && it.ctx.counter.is_none()
            && g.player(it.controller).alive
    }) else {
        return Ok(false);
    };
    let d = g.db.get(spell);
    let (creature, land, is_perm, cmc) = (d.creature, d.land, d.perm, d.cmc);
    let removal = d.tags.str(crate::tag::Tag::Rem).is_some() || d.tag(crate::tag::Tag::Wipe);
    let held = |g: &Game, name: &str| g.player(q).hand.iter().copied().find(|&c| cname(g, c) == name);
    if held(g, crate::impls::t3_korvold::IMPS).is_some() && crate::impls::t3_korvold::imps_mischief(g, q, id)? {
        return Ok(true); // Imp's Mischief (Tier 3 Tergrid): Misdirection that costs life
    }
    if held(g, crate::impls::t45_yuriko::SPECIMEN).is_some() && crate::impls::t45_yuriko::specimen_response(g, q, id)? {
        return Ok(true); // Hydroelectric Specimen (Tiers 4/5 yuriko): flashed in, the spell's target becomes it
    }
    let (mis, com, sub) = (held(g, "Misdirection"), held(g, "Commandeer"), held(g, "Sudden Substitution"));
    // Misdirection: a spell aimed at the permanent we would protect
    if let (Some(mis), Some(t)) = (mis, it.ctx.target.filter(|_| it.ctx.face.is_none()))
        && g.perm(t).owner == q
        && (pval(g, t) >= 4.0 || g.perm(t).is_cmd)
        && !land
        && would_redirect(g, q, id)
    {
        let (gn, pips) = cost_of(g, q, mis).parts();
        let affordable =
            can_pay_price(g, q, mis, gn, &pips, false) || crate::engine::altcost::available(g, q, mis, Some(spell));
        if affordable && pay_response(g, q, mis, spell, true)? {
            return misdirect(g, q, id);
        }
    }
    // Commandeer / Sudden Substitution: a noncreature spell worth having, or aimed at us
    if creature || land {
        return Ok(false);
    }
    let aimed_at_us = it.ctx.target.is_some_and(|t| g.perm(t).owner == q) || it.ctx.face == Some(q);
    let value = if is_perm { cmc as f64 } else { 0.0 };
    if !((is_perm && cmc >= 3) || (aimed_at_us && removal && it.imp >= 4.0)) {
        return Ok(false);
    }
    if let Some(com) = com {
        let (gn, pips) = cost_of(g, q, com).parts();
        let mana = can_pay_price(g, q, com, gn, &pips, false);
        if (mana || it.imp >= 6.0 || value >= 4.0 || aimed_at_us) && pay_response(g, q, com, spell, true)? {
            return commandeer(g, q, id);
        }
    }
    if let Some(sub) = sub {
        let junk: Vec<PermId> = g
            .player(q)
            .perms
            .iter()
            .copied()
            .filter(|&m| g.perm(m).on_bf && g.is_creature(m) && !g.perm(m).phased && !g.perm(m).is_cmd)
            .collect();
        if let Some(m) = min_by(&junk, |m| pval(g, m))
            && (pval(g, m) < 3.0 || aimed_at_us)
            && pval(g, m) + 1.0 < value.max(it.imp)
            && pay_response(g, q, sub, spell, false)?
        {
            return substitute(g, id, m);
        }
    }
    Ok(false)
}

/// would Misdirection change anything: the spell's single target is q's, and the caster has another permanent for it
pub(crate) fn would_redirect(g: &Game, q: PlayerId, id: u32) -> bool {
    let Some(i) = stack_index(g, id) else { return false };
    let it = &g.stack[i];
    let Some(t) = it.ctx.target else { return false };
    crate::human::redirect::single_target(g, it)
        && g.perm(t).owner == q
        && !other_permanent_targets(g, it, t).is_empty()
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, "Dizzy Spell")?;
    c.resolve = Some(dizzy_resolve);
    c.hand_defend = Some(dizzy_defend);
    c.hand_options = Some(dizzy_transmute_opts);
    r.card(db, "Into the Flood Maw")?.resolve = Some(maw_resolve);
    r.card(db, "Abeyance")?.resolve = Some(abeyance_resolve);
    for name in
        ["Daze", "Flare of Denial", "Disrupting Shoal", "Misdirection", "Snapback", "Commandeer", "Mindbreak Trap"]
    {
        r.card(db, name)?.alt_cost = Some(ALT_COST);
    }
    r.card(db, "Commandeer")?.resolve = Some(commandeer_resolve);
    for name in ["Mystic Snake", "Spellstutter Sprite"] {
        let c = r.card(db, name)?;
        c.etb = Some(counter_etb);
        super::partials::at_once(c, Event::Etb, true);
        *c = c.enter_trigger(Event::Etb); // its enters trigger, run at once
    }
    r.card(db, crate::engine::stack::CAST_COUNTER)?.self_cast = Some(coatl_cast);
    Ok(())
}

/// the legendary creature q would sacrifice for Louisoix's Sacrifice (card `ctr`): the least valuable, if worth less than
/// `imp`, of those whose loss leaves the rest of the cost payable (not one that makes the {U} it needs)
pub fn louisoix_fodder(g: &Game, q: PlayerId, ctr: CardId, imp: f64) -> Option<PermId> {
    let legends: Vec<PermId> = g
        .player(q)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && x.cd.is_some() && g.is_creature(m) && super::mine::is_legendary(g, m)
        })
        .collect();
    let (gn, pips) = crate::engine::stack::sacrifice_cost(g, q, ctr);
    let payable = |m: PermId| {
        let mut without = g.clone();
        without.perm_mut(m).tapped = true;
        can_pay_price(&without, q, ctr, gn, &pips, false)
    };
    let cheap: Vec<PermId> = legends.into_iter().filter(|&m| sac_worth(g, m) < imp && payable(m)).collect();
    min_by(&cheap, |m| sac_worth(g, m))
}

// ------------------------------------------------------------------ Louisoix's Sacrifice
/// The AI q with Louisoix's Sacrifice in hand answers an opponent's important activated or triggered ability on the
/// stack (item `item`): {U}, and as the additional cost sacrifice a legendary creature or pay {2}. The AI pays {2}
/// when it can, else sacrifices its least valuable legendary creature if that is worth less than the ability.
/// (Countering a noncreature spell is the card's `ctr=nc` tag, `stack::counter_cost` adds the {2}.)
/// Returns true if it was cast.
pub fn louisoix_answer(g: &mut Game, q: PlayerId, item: u32) -> Res<bool> {
    let Some(it) = g.stack.iter().find(|x| x.id == item).cloned() else { return Ok(false) };
    if it.kind == StackKind::Spell || it.controller == q || it.countered {
        return Ok(false);
    }
    let Some(c) = g.player(q).hand.iter().copied().find(|&x| cname(g, x) == "Louisoix's Sacrifice") else {
        return Ok(false);
    };
    if g.humans.get(q).is_some() || !castable(g, q, c, "hand") {
        return Ok(false);
    }
    let (gn, pips) = crate::engine::stack::sacrifice_cost(g, q, c);
    let (tn, tp) = crate::engine::cast::price_with(g, q, c, 2, "").parts(); // or pay {2} more: in the one total
    let sac = if can_pay_price(g, q, c, tn, &tp, false) {
        None
    } else {
        match louisoix_fodder(g, q, c, crate::engine::stack::value_seen_by(g, q, &it)) {
            Some(m) => Some(m),
            None => return Ok(false),
        }
    };
    // mana abilities first, then the sacrifice (CR 601.2g, h): the legend may be what pays the {U}
    if let Some(m) = sac {
        if !pay_price(g, q, c, gn, &pips, false)? {
            return Ok(false);
        }
        crate::glog!(g, "    {} sacrifices {} to Louisoix's Sacrifice", pname(g, q), g.perm(m).name);
        // (what the sacrifice sets off may pay mana of its own: this spell's record is kept)
        let spent = crate::engine::cast::take_mana_record(g, q);
        die(g, m, "sac")?;
        crate::engine::cast::put_mana_record(g, spent);
    } else if !pay_price(g, q, c, tn, &tp, false)? {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(q).hand, c);
    crate::glog!(g, "    {} casts Louisoix's Sacrifice: {} is countered", pname(g, q), it.name);
    let aimed = Ctx { counter: Some(item), ..Ctx::default() };
    let Some((who, now)) = cast_window(g, q, c, "hand", aimed, 4.0, vec![])? else { return Ok(true) };
    let item = now.counter.unwrap_or(item);
    g.last_counter = Some(c);
    if let Some(owner) = g.stack.iter().find(|x| x.id == item).map(|x| x.controller) {
        crate::t6stats::counter_hit(g, who, c, owner);
    }
    if let Some(x) = g.stack.iter_mut().find(|x| x.id == item) {
        x.countered = true;
        x.countered_by = Some(c);
    }
    g.player_mut(q).gy.push(c);
    Ok(true)
}
