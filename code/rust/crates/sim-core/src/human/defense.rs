//! Practice mode: a person's own plays where the engine's hooks make the AI's. The AI uses the cards below through
//! `hand_defend`, `hand_blocks`, `land_defend` and its triggers; nothing of a person's is cast, activated, sacrificed
//! or paid that way, so the person gets the same cards here, with the choices they print.

use super::{cards::pick_perm, choices, mana};
use crate::engine::values::untargetable;
use crate::engine::{self, stack, zones};
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::vondam_elspeth::may_target;
use crate::state::{Ctx, Game};
use crate::sym::intern;
use std::cell::Cell;

/// "you may pay": p is asked, and pays from their floating mana and untapped sources. False when they can't or won't.
pub fn may_pay(g: &mut Game, p: PlayerId, generic: u32, pips: &str, what: &str, prompt: &str) -> Res<bool> {
    Ok(mana::pay_cost_ask(g, p, generic, pips, what, Some(prompt.to_string()))?.ok())
}

/// p could pay it (no question, nothing is tapped)
pub fn can_pay(g: &Game, p: PlayerId, generic: u32, pips: &str) -> bool {
    mana::can_tap_to_pay(g, p, generic, pips)
}

/// a hybrid symbol: paid with whichever of the two p can pay
pub fn may_pay_either(g: &mut Game, p: PlayerId, a: &str, b: &str, what: &str, prompt: &str) -> Res<bool> {
    let pips = if can_pay(g, p, 0, a) { a } else { b };
    may_pay(g, p, 0, pips, what, prompt)
}

/// the attacking creatures p's spell or ability may target
fn attackers(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.in_combat.iter().copied().filter(|&m| stands(g, m) && may_target(g, p, m)).collect()
}

fn stands(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased && g.is_creature(m)
}

/// A person's spells whose AI version is a hook of its own. `None`: not one of these. `Some(true)`: it goes back to
/// its owner's hand (buyback) instead of the graveyard.
pub fn resolve_spell(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Option<bool>> {
    match &*g.db.get(c).name {
        "Aetherize" => {
            // "Return all attacking creatures to their owner's hand."
            for a in g.in_combat.clone() {
                if !stands(g, a) {
                    continue;
                }
                if g.perm(a).token {
                    zones::leave(g, a)?;
                } else {
                    zones::bounce(g, a)?;
                }
            }
        }
        "Constant Mists" => {
            g.fog = Some(g.turn_stamp());
            crate::glog!(g, "    Constant Mists prevents all combat damage this turn");
            return Ok(Some(ctx.mode == Some(intern("buyback"))));
        }
        "Razorgrass Ambush // Razorgrass Field" => {
            // "deals 3 damage to target attacking or blocking creature"
            let none = crate::cards::Colors::NONE;
            if let Some(t) = ctx.target.filter(|&t| crate::impls::yoshimaru_p7::combatants(g, p, none).contains(&t)) {
                choices::apply_damage_by(g, p, super::Target::Perm(t), 3, "Razorgrass Ambush", "burn", None)?;
            }
        }
        "Icy Reception" => {
            // the second mode: "Target creature gets -5/-0 until end of turn." (the first is cast at a spell)
            let Some(t) = ctx.target.filter(|_| ctx.counter.is_none()) else { return Ok(None) };
            if stands(g, t) {
                crate::impls::common::eot(g, t, -5, 0);
            }
        }
        "Amazing Acrobatics" => {
            // "Tap one or two target creatures."
            if ctx.counter.is_some() || ctx.perms.is_empty() {
                return Ok(None);
            }
            for &m in &ctx.perms {
                if stands(g, m) && crate::engine::ward::pay_ward(g, p, m)? {
                    g.perm_mut(m).tapped = true;
                    crate::glog!(g, "    {} is tapped", g.perm(m).name);
                }
            }
        }
        _ => return Ok(None),
    }
    Ok(Some(false))
}

/// a person's "target opponent"
pub fn pick_opponent(g: &Game, p: PlayerId, what: &str, colours: crate::cards::Colors) -> Res<Option<PlayerId>> {
    let opps = crate::engine::values::target_opponents(g, p, colours);
    if opps.is_empty() {
        return Ok(None);
    }
    let labels: Vec<String> = opps.iter().map(|&q| g.player(q).name.to_string()).collect();
    let k = choices::choose(g, p, "target", &format!("{what}: which opponent?"), &labels, None, None)?.unwrap_or(0);
    Ok(Some(opps[k]))
}

/// "... reveals their hand. You choose a card from it": p (a person) picks which of q's `cards` q discards
pub fn take_from(g: &mut Game, p: PlayerId, q: PlayerId, cards: &[CardId], what: &str) -> Res {
    if cards.is_empty() {
        crate::glog!(g, "    {what}: no card to take");
        return Ok(());
    }
    let labels: Vec<String> = cards.iter().map(|&c| g.db.get(c).name.to_string()).collect();
    let prompt = format!("{what}: {} discards which card?", g.player(q).name);
    let k = choices::choose(g, p, "choose", &prompt, &labels, None, None)?.unwrap_or(0);
    crate::glog!(g, "    {what}: {} discards {}", g.player(q).name, g.db.get(cards[k]).name);
    zones::discard_cards(g, q, &[cards[k]])
}

/// "Tap one or two target creatures", as an extra mode a person may leave out
pub fn tap_creatures(g: &mut Game, p: PlayerId, what: &str) -> Res {
    let mut picked: Vec<PermId> = vec![];
    for i in 0..2 {
        let all: Vec<PermId> = g
            .players
            .iter()
            .filter(|q| q.alive)
            .flat_map(|q| q.perms.iter().copied())
            .filter(|&m| g.is_creature(m) && !g.perm(m).phased && may_target(g, p, m) && !picked.contains(&m))
            .filter(|&m| !crate::engine::values::protected_from(g, m, crate::cards::Colors::from_letters("U"))) // Amazing Acrobatics is blue
            .collect();
        let prompt = format!("{what}: also tap which creature? ({} of up to 2)", i + 1);
        let Some(m) = pick_perm(g, p, "target", &prompt, &all, Some("no more"))? else { break };
        picked.push(m);
    }
    // every ward is settled before any is tapped: an unpaid one counters all of it (CR 702.21a)
    crate::engine::damage::targeted(g, p, &picked, |g| {
        for &m in &picked {
            g.perm_mut(m).tapped = true;
            crate::glog!(g, "    {} is tapped", g.perm(m).name);
        }
        Ok(())
    })
}

/// "You may cast it without paying its mana cost", once a person has said yes: they choose its targets and whatever
/// else it asks. `c` is already out of its zone. False: they cancelled (nothing was cast).
pub fn cast_free(g: &mut Game, p: PlayerId, c: CardId, owner: Option<PlayerId>) -> Res<bool> {
    let Some((mut ctx, costs)) = super::triggers_t1::free_cast(g, p, c)? else { return Ok(false) };
    ctx.owner = owner;
    let cast = crate::engine::cast::cast_held(g, p, c, "lib", "exile", ctx, |h| {
        // (a cost increase is still paid, CR 601.2f, 118.9d)
        if !crate::engine::cast::pay_free_resolving(h, p, c, "exile")?.ok() {
            return Ok(false);
        }
        super::specs::pay_costs(h, p, c, &costs)?;
        crate::glog!(h, "    {} casts {} without paying its mana cost", h.player(p).name, h.db.get(c).name);
        Ok(true)
    })?;
    Ok(cast.was_cast())
}

/// the same, asking first
pub fn may_cast_free(g: &mut Game, p: PlayerId, c: CardId, owner: Option<PlayerId>, what: &str) -> Res<bool> {
    if !crate::engine::cast::castable(g, p, c, "lib") || (g.db.get(c).tag(crate::tag::Tag::Ctr) && g.stack.is_empty()) {
        return Ok(false);
    }
    let ask = format!("{what}: cast {} without paying its mana cost?", g.db.get(c).name);
    Ok(choices::yes_no(g, p, &ask)? && cast_free(g, p, c, owner)?)
}

/// "... exiles a card from their hand or a permanent they control": the person chooses which
pub fn exile_own(g: &mut Game, p: PlayerId, what: &str) -> Res {
    let hand = crate::engine::values::hand_proper(g, p);
    let mine: Vec<PermId> =
        g.player(p).perms.iter().chain(&g.player(p).lands).copied().filter(|&m| !g.perm(m).phased).collect();
    let mut labels: Vec<String> = hand.iter().map(|&c| format!("{} (from your hand)", g.db.get(c).name)).collect();
    labels.extend(mine.iter().map(|&m| format!("{} (on the battlefield)", g.perm(m).name)));
    if labels.is_empty() {
        return Ok(());
    }
    let prompt = format!("{what}: exile which card or permanent?");
    let k = choices::choose(g, p, "choose", &prompt, &labels, None, None)?.unwrap_or(0);
    match hand.get(k) {
        Some(&c) => {
            let i = g.player(p).hand.iter().position(|&x| x == c).unwrap();
            g.player_mut(p).hand.remove(i);
            g.player_mut(p).exile.push(c);
            crate::glog!(g, "    {} exiles {} ({what})", g.player(p).name, g.db.get(c).name);
            Ok(())
        }
        None => zones::exile_perm(g, mine[k - hand.len()]),
    }
}

// ------------------------------------------------------------------ abilities the AI takes through hooks
/// Spore Frog: "Sacrifice this creature: Prevent all combat damage that would be dealt this turn."
pub fn spore_frog(g: &mut Game, p: PlayerId, m: PermId) -> Res<Option<String>> {
    let cd = g.perm(m).card();
    crate::glog!(g, "  {} sacrifices Spore Frog", g.player(p).name);
    zones::die(g, m, "sac")?;
    stack::ability_run_w(g, p, None, Some(cd), "prevent all combat damage this turn", None, None, 0.0, |g, _| {
        g.fog = Some(g.turn_stamp());
        crate::glog!(g, "    Spore Frog prevents all combat damage this turn");
        Ok(())
    })?;
    Ok(None)
}

/// Kor Haven: "{1}{W}, {T}: Prevent all combat damage that would be dealt by target attacking creature this turn."
pub fn kor_haven(g: &mut Game, p: PlayerId, l: PermId) -> Res<Option<String>> {
    if g.perm(l).tapped {
        return Ok(Some("Kor Haven is tapped.".into()));
    }
    let cands = attackers(g, p);
    if cands.is_empty() {
        return Ok(Some("Kor Haven needs an attacking creature to target.".into()));
    }
    let prompt = "Kor Haven: prevent the combat damage of which attacking creature?";
    let Some(t) = pick_perm(g, p, "target", prompt, &cands, Some("cancel"))? else { return Ok(None) };
    // (the Haven taps for this: it can't also pay it)
    g.perm_mut(l).tapped = true;
    if let Some(why) = mana::pay_from_pool(g, p, 1, "W") {
        g.perm_mut(l).tapped = false;
        return Ok(Some(format!("Can't activate Kor Haven. {why}")));
    }
    if !crate::engine::ward::pay_ward(g, p, t)? {
        return Ok(None);
    }
    let cd = g.perm(l).card();
    let at = Cell::new(t);
    let aim = stack::aim_cell(&at, move |g, n| attackers(g, p).contains(&n));
    stack::ability_run_w(g, p, None, Some(cd), "prevent its combat damage", None, aim, 0.0, |g, _| {
        let t = at.get();
        if stands(g, t) {
            g.perm_mut(t).eot_kw.push(crate::engine::repl::NO_COMBAT_DAMAGE);
            crate::glog!(g, "    Kor Haven: {} deals no combat damage this turn", g.perm(t).name);
        }
        Ok(())
    })?;
    Ok(None)
}

/// the creatures blocking `m` or blocked by it in the combat being resolved
fn fighting_with(g: &Game, p: PlayerId, m: PermId) -> Vec<PermId> {
    g.block_pairs
        .iter()
        .filter_map(|&(a, b)| (a == m).then_some(b).or_else(|| (b == m).then_some(a)))
        .filter(|&x| stands(g, x) && (g.perm(x).owner == p || !untargetable(g, x)) && may_target(g, p, x))
        .filter(|&x| !crate::engine::values::protected_from(g, x, crate::engine::values::colors_of(g, m)))
        .collect()
}

/// Cromat's abilities: each {two colours}. `k`: destroy, flying, +1/+1, put on top of its owner's library (its
/// regeneration is asked for as it would be destroyed)
pub fn cromat(g: &mut Game, p: PlayerId, m: PermId, k: usize) -> Res<Option<String>> {
    let pips = ["WB", "UR", "RW", "GU"][k];
    let mut target = None;
    if k == 0 {
        let cands = fighting_with(g, p, m);
        if cands.is_empty() {
            return Ok(Some("Cromat needs a creature blocking or blocked by it to target.".into()));
        }
        let prompt = "Cromat: destroy which creature blocking or blocked by it?";
        let Some(t) = pick_perm(g, p, "target", prompt, &cands, Some("cancel"))? else { return Ok(None) };
        target = Some(t);
    }
    if let Some(why) = mana::pay_from_pool(g, p, 0, pips) {
        return Ok(Some(format!("Can't activate Cromat. {why}")));
    }
    if let Some(t) = target
        && !crate::engine::ward::pay_ward(g, p, t)?
    {
        return Ok(None);
    }
    let what =
        ["destroy it", "flying until end of turn", "+1/+1 until end of turn", "on top of its owner's library"][k];
    // (only the first ability targets: the others are on the source)
    let at = Cell::new(target.unwrap_or(m));
    let aim = target.and_then(|_| stack::aim_cell(&at, move |g, n| fighting_with(g, p, m).contains(&n)));
    stack::ability_run_w(g, p, Some(m), None, what, None, aim, 0.0, |g, _| {
        match (k, target.map(|_| at.get())) {
            (0, Some(t)) if stands(g, t) => {
                zones::die(g, t, "destroy")?;
            }
            (1, _) if g.perm(m).on_bf => crate::impls::partials::eot_kw(g, m, "flying"),
            (2, _) if g.perm(m).on_bf => crate::impls::common::eot(g, m, 1, 1),
            (3, _) if g.perm(m).on_bf => crate::engine::removal::apply_removal(g, Some(p), m, "top", None)?,
            _ => {}
        }
        engine::life::check_state(g)
    })?;
    Ok(None)
}

/// Sisters of Stone Death: "{B}{G}: Exile target creature blocking or blocked by Sisters of Stone Death."
pub fn sisters(g: &mut Game, p: PlayerId, m: PermId) -> Res<Option<String>> {
    let cands = fighting_with(g, p, m);
    if cands.is_empty() {
        return Ok(Some("Sisters of Stone Death needs a creature blocking or blocked by it to target.".into()));
    }
    let prompt = "Sisters of Stone Death: exile which creature?";
    let Some(t) = pick_perm(g, p, "target", prompt, &cands, Some("cancel"))? else { return Ok(None) };
    if let Some(why) = mana::pay_from_pool(g, p, 0, "BG") {
        return Ok(Some(format!("Can't activate Sisters of Stone Death. {why}")));
    }
    if !crate::engine::ward::pay_ward(g, p, t)? {
        return Ok(None);
    }
    let at = Cell::new(t);
    let aim = stack::aim_cell(&at, move |g, n| fighting_with(g, p, m).contains(&n));
    stack::ability_run_w(g, p, Some(m), None, "exile it", None, aim, 0.0, |g, _| {
        let t = at.get();
        if stands(g, t) {
            let (d, name) = (g.perm(t).owner, g.perm(t).name);
            *g.player_mut(d).lost_names.entry(name).or_insert(0) += 1;
            zones::exile_perm(g, t)?;
        }
        Ok(())
    })?;
    Ok(None)
}

/// Tajic, Legion's Edge: "{R}{W}: Tajic gains first strike until end of turn."
pub fn tajic(g: &mut Game, p: PlayerId, m: PermId) -> Res<Option<String>> {
    if let Some(why) = mana::pay_from_pool(g, p, 0, "RW") {
        return Ok(Some(format!("Can't activate Tajic. {why}")));
    }
    stack::ability_run_w(g, p, Some(m), None, "first strike until end of turn", None, None, 0.0, |g, _| {
        if g.perm(m).on_bf {
            crate::impls::partials::eot_kw(g, m, "first strike");
        }
        Ok(())
    })?;
    Ok(None)
}

/// Sensei's Divining Top: "{1}: Look at the top three cards of your library, then put them back in any order."
pub fn top_look(g: &mut Game, p: PlayerId, m: PermId) -> Res<Option<String>> {
    let cost = crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0);
    if let Some(why) = mana::pay_from_pool(g, p, cost, "") {
        return Ok(Some(format!("Can't activate Sensei's Divining Top. {why}")));
    }
    stack::ability_run_w(g, p, Some(m), None, "look at the top three", None, None, 0.0, |g, _| {
        let n = g.player(p).library.len().min(3);
        let mut left: Vec<CardId> = (0..n).filter_map(|_| g.player_mut(p).library.pop()).collect();
        let mut order = vec![]; // top first
        while !left.is_empty() {
            let labels: Vec<String> = left.iter().map(|&c| g.db.get(c).name.to_string()).collect();
            let prompt = match order.len() {
                0 => "Sensei's Divining Top: which card goes on top?",
                _ => "Sensei's Divining Top: which card goes next?",
            };
            let k = choices::choose(g, p, "choose", prompt, &labels, None, None)?.unwrap_or(0);
            order.push(left.remove(k));
        }
        g.player_mut(p).library.extend(order.iter().rev());
        Ok(())
    })?;
    Ok(None)
}

/// Sensei's Divining Top: "{T}: Draw a card, then put Sensei's Divining Top on top of its owner's library."
pub fn top_draw(g: &mut Game, p: PlayerId, m: PermId) -> Res<Option<String>> {
    if g.perm(m).tapped {
        return Ok(Some("Sensei's Divining Top is tapped.".into()));
    }
    g.perm_mut(m).tapped = true;
    stack::ability_run_w(g, p, Some(m), None, "draw a card, Top goes on top", None, None, 0.0, |g, _| {
        crate::impls::topdeck::draw_then_top(g, p, m)
    })?;
    Ok(None)
}

/// Scroll Rack: "{1}, {T}: Exile any number of cards from your hand face down. Put that many cards from the top of your
/// library into your hand. Then look at the exiled cards and put them on top of your library in any order."
pub fn scroll_rack(g: &mut Game, p: PlayerId, m: PermId) -> Res<Option<String>> {
    if g.perm(m).tapped {
        return Ok(Some("Scroll Rack is tapped.".into()));
    }
    if let Some(why) = mana::pay_from_pool(g, p, 1, "") {
        return Ok(Some(format!("Can't activate Scroll Rack. {why}")));
    }
    g.perm_mut(m).tapped = true;
    stack::ability_run_w(
        g,
        p,
        Some(m),
        None,
        "exchange cards with the top of the library",
        None,
        None,
        0.0,
        |g, _| {
            let mut away: Vec<CardId> = vec![];
            loop {
                let hand = engine::values::hand_proper(g, p);
                if hand.is_empty() {
                    break;
                }
                let labels: Vec<String> = hand.iter().map(|&c| g.db.get(c).name.to_string()).collect();
                let prompt = "Scroll Rack: exile which card from your hand?";
                let Some(k) = choices::choose(g, p, "choose", prompt, &labels, Some("that's all"), None)? else {
                    break;
                };
                let pl = g.player_mut(p);
                let i = pl.hand.iter().position(|&x| x == hand[k]).unwrap();
                away.push(pl.hand.remove(i));
            }
            let n = away.len().min(g.player(p).library.len());
            for _ in 0..n {
                if let Some(c) = g.player_mut(p).library.pop() {
                    g.player_mut(p).hand.push(c);
                }
            }
            let mut order = vec![]; // top first
            while !away.is_empty() {
                let labels: Vec<String> = away.iter().map(|&c| g.db.get(c).name.to_string()).collect();
                let prompt = "Scroll Rack: which exiled card goes on top next?";
                let k = choices::choose(g, p, "choose", prompt, &labels, None, None)?.unwrap_or(0);
                order.push(away.remove(k));
            }
            g.player_mut(p).library.extend(order.iter().rev());
            Ok(())
        },
    )?;
    Ok(None)
}
