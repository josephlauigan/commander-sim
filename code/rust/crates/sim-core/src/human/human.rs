//! The human seat's turn: priority in the main phases, and the actions a player takes (tap for mana, play a land,
//! cast a spell, pass) (Python's `play/human.py`). Each action is checked by `legal` first; an illegal one is refused
//! with the reason and the player keeps priority.
//!
//! Actions are JSON objects, the same from the text client and the browser:
//!   {"do": "tap", "source": id, "colour": "B"}   a mana source from `mana::sources`
//!   {"do": "land", "card": i}                    the i-th card in hand as your land drop
//!   {"do": "cast", "card": i}                    the i-th card in hand
//!   {"do": "cast", "zone": "cmd"}                your commander from the command zone
//!   {"do": "cast", "zone": "cmd", "cmd": 1}      with Partner: the second commander (0, the default, is the first
//!                                                in the zone; "cmd" may also be the commander's name)
//!   {"do": "use", "perm": i}                     an ability of your i-th permanent (Equip, loyalty, ...)
//!   {"do": "use", "token": "Clue"}               crack a Clue, eat a Food or use a Blood token (a count, not a permanent)
//!   {"do": "pass"}
//! Follow-up questions (which target, which ability) come back as 'target' / 'choose' requests.
//!
//! The `view` the page wants in `data` is added by the `Human` itself (see `human/mod.rs`).

use super::mana::Spending;
use super::{Target, abilities, cards, choices, human_of, legal, mana, specs};
use crate::control::{Answer, Human, Request};
use crate::engine::cost::{Cost, Paid};
use crate::engine::stack;
use crate::engine::values::epow;
use crate::engine::zones;
use crate::engine::{self, cast, turn};
use crate::flow::Res;
use crate::flow::Stop;
use crate::hooks::{Action, Event};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::t45_chulane_kinnan::winnower_x_ok;
use crate::satsum::SatSum;
use crate::state::{CopyPass, Ctx, DataKey, Game, StackItem, StackKind, Step, Val};
use crate::sym::intern;
use crate::tag::Tag;
use serde_json::{Value, json};
use std::sync::Arc;

fn name_of(g: &Game, p: PlayerId) -> String {
    g.player(p).name.to_string()
}

fn card_name(g: &Game, c: CardId) -> String {
    g.db.get(c).name.to_string()
}

fn perm_name(g: &Game, m: PermId) -> String {
    g.perm(m).name.to_string()
}

fn tell_invalid(h: &Arc<dyn Human>, p: PlayerId, why: &str) {
    h.tell(p, intern("invalid"), why);
}

fn step_name(g: &Game) -> &'static str {
    match g.step {
        Step::Main1 => "Main phase 1",
        Step::Main2 => "Main phase 2",
        _ => "Your turn",
    }
}

/// the action object of an answer (anything else: an empty one, which is not a known action)
fn action_of(ans: Answer) -> Value {
    match ans {
        Answer::Action(v) if v.is_object() => v,
        _ => json!({}),
    }
}

fn do_of(act: &Value) -> &str {
    act.get("do").and_then(Value::as_str).unwrap_or("")
}

/// `act[key]` as an index (Python's `isinstance(i, int)`, so not a bool or a float)
fn index_of(act: &Value, key: &str) -> Option<usize> {
    act.get(key).and_then(Value::as_u64).map(|x| x as usize)
}

/// p's main phase, played by the person: act until they pass (Python's `human_main`)
pub fn human_main(g: &mut Game, p: PlayerId, _post: bool) -> Res {
    let Some(h) = human_of(g, p) else { return Ok(()) };
    while !g.over && g.player(p).alive {
        let prompt = format!("{}: you have priority", step_name(g));
        let req = Request { kind: intern("priority"), prompt, choices: vec![], data: json!({}) };
        // a closed or rewound session answers Cancel: unwind the game (Python's ask raises Cancelled); treating it as an
        // unknown action looped forever, telling "invalid" each time
        let ans = h.ask(g, p, req);
        if ans == Answer::Cancel {
            return Err(Stop::Cancelled);
        }
        let act = action_of(ans);
        if do_of(&act) == "pass" {
            return Ok(());
        }
        if let Some(why) = apply(g, p, &act)? {
            tell_invalid(&h, p, &why);
        }
    }
    Ok(())
}

/// the stack for the page, top first: each item's card, controller and what it targets (Python's `stack_view`)
pub fn stack_view(g: &Game) -> Vec<Value> {
    let mut out = vec![];
    for it in g.stack.iter().rev() {
        let name = match it.card {
            Some(c) => card_name(g, c),
            None => it.name.clone(),
        };
        let mut d = json!({
            "name": name,
            "controller": name_of(g, it.controller),
            "key": &*g.player(it.controller).key,
            "kind": match it.kind { StackKind::Spell => "spell", StackKind::Ability => "ability", StackKind::Trigger => "trigger" },
        });
        if it.kind != StackKind::Spell {
            d["text"] = json!(it.name);
        } else if it.ctx.x > 0 {
            d["x"] = json!(it.ctx.x); // the X it was cast with
        }
        if let Some(t) = it.ctx.counter.or(it.ctx.aim) {
            if let Some(tc) = g.stack.iter().find(|x| x.id == t).and_then(|x| x.card) {
                d["target"] = json!(card_name(g, tc));
            }
        } else if let Some(t) = it.ctx.target {
            d["target"] = json!(perm_name(g, t));
        }
        out.push(d);
    }
    out
}

/// q's auto-pass setting: 'respond' (asked only when you could do something, plus opponents' spells, attacks on you
/// and the end of each other turn), 'stack' (every spell, ability and trigger too) or 'all' (every step)
pub fn autopass(g: &Game, q: PlayerId) -> &'static str {
    match human_of(g, q).and_then(|h| h.autopass()) {
        Some(m @ ("respond" | "stack" | "all")) => m,
        _ => "respond",
    }
}

/// q (the person) gets priority with something on the stack. Your own spell: only when you hold a card that copies
/// it, or with auto-pass off; anyone else's: always. An ability or trigger: when you could do something about it, or
/// always with auto-pass at 'stack' or 'all'
pub fn stack_priority(g: &mut Game, q: PlayerId) -> Res {
    let mode = autopass(g, q);
    let Some(top) = g.stack.last().cloned() else { return Ok(()) };
    // under split second a stop only for someone with a special action to take (foretell, turning a face-down
    // permanent up): nothing else is open
    if engine::cast::split_second_up(g) && responses(g, q, false).is_empty() {
        return Ok(());
    }
    if top.kind != StackKind::Spell {
        // Thassa's Oracle's own trigger, with Demonic Consultation / Tainted Pact in hand: the window to cast it;
        // your own important ability, with Peter Parker's Camera ready to copy it: you get priority
        // your Urza's Saga's chapter III, while the Saga is yours: the window to make one more Construct first
        let saga = top.controller == q
            && top.name.contains("chapter III")
            && top.ctx.source.is_some_and(|l| g.player(q).lands.contains(&l));
        let own = super::thanos::oracle_window(g, q, &top)
            || super::urdragon::camera_window(g, q, &top)
            || saga
            || crate::impls::kr_weaponry::person_window(g, q, &top); // Thran Weaponry with a Key to answer it
        if top.controller == q && mode != "all" && !own {
            return Ok(());
        }
        if mode == "respond" && !own && !can_respond(g, q) {
            return Ok(());
        }
        let who = if top.controller == q {
            if top.kind == StackKind::Ability { "You activate".to_string() } else { "Your trigger:".to_string() }
        } else {
            let n = name_of(g, top.controller);
            if top.kind == StackKind::Ability { format!("{n} activates") } else { format!("{n} has a trigger:") }
        };
        return respond(g, q, &format!("{who} {}", top.name), top.card, Some(top.controller));
    }
    if top.controller == q
        && mode != "all"
        && !copy_window(g, q, top.card)
        && !crate::impls::near_death::person_spell_window(g, q, &top)
    {
        return Ok(());
    }
    // a copy: a stop only when they could do something, and passing on one passes on the rest of its batch while nothing
    // changes (thirty copies of a storm are one question)
    let mut pass = None;
    if top.zone == "copy" {
        let now = copy_pass(g, q, &top);
        if let Some(last) = g.copy_pass.iter_mut().find(|x| x.who == q)
            && last.covers(&now)
        {
            *last = now;
            return Ok(());
        }
        if mode == "respond" && now.menu.is_empty() {
            return Ok(());
        }
        pass = Some(now);
    }
    // (a copy nobody cast, `cast::copy_spell`, is nobody's cast)
    let copied = top.zone == "copy" && top.name.starts_with("copy of ");
    let who = match (top.controller == q, copied) {
        (true, false) => "You cast".to_string(),
        (false, false) => format!("{} casts", name_of(g, top.controller)),
        (true, true) => "Your copy of".to_string(),
        (false, true) => format!("{}'s copy of", name_of(g, top.controller)),
    };
    let tc = top.card.map(|c| card_name(g, c)).unwrap_or_default();
    let aim = top.ctx.counter.or(top.ctx.aim);
    let what = match aim.and_then(|t| g.stack.iter().find(|x| x.id == t)).and_then(|x| x.card) {
        Some(t) => format!("{tc} (countering {})", card_name(g, t)),
        None => tc,
    };
    let n = g.stack_pushes;
    respond(g, q, &format!("{who} {what}"), top.card, Some(top.controller))?;
    if let Some(now) = pass.filter(|_| g.stack_pushes == n) {
        g.copy_pass.retain(|x| x.who != q);
        g.copy_pass.push(now); // they passed
    }
    Ok(())
}

/// the copy `top` as q sees it now, for `CopyPass::covers`
fn copy_pass(g: &mut Game, q: PlayerId, top: &StackItem) -> CopyPass {
    g.responding += 1; // instant speed: sorcery-speed abilities aren't offered
    let menu = responses(g, q, true);
    g.responding -= 1;
    let fatal = copy_hurts(g, q, top);
    let pl = g.player(q);
    let c = &top.ctx;
    CopyPass {
        who: q,
        card: top.card,
        by: top.controller,
        does: Ctx {
            target: c.target,
            face: c.face,
            counter: c.counter,
            perms: c.perms.clone(),
            faces: c.faces.clone(),
            cards: c.cards.clone(),
            x: c.x,
            kicks: c.kicks,
            mode: c.mode,
            deluge_x: c.deluge_x,
            overload: c.overload,
            ..Ctx::default()
        },
        id: top.id,
        pushes: g.stack_pushes,
        menu,
        held: pl.hand.clone(),
        board: pl.perms.iter().chain(&pl.lands).map(|&m| (m, g.perm(m).tapped)).collect(),
        tokens: [pl.treasures, pl.foods, pl.clues, pl.bloods, pl.incubator.max(0) as u32],
        pool: pl.pool.clone(),
        fatal,
    }
}

/// would resolving the copy `top`, as things are, put q out of the game or take a permanent of theirs it aims at
/// (tried on a copy of the game where every person cancels whatever they are asked)
fn copy_hurts(g: &Game, q: PlayerId, top: &StackItem) -> bool {
    let Some(card) = top.card else { return false };
    let aimed: Vec<PermId> = top
        .ctx
        .target
        .iter()
        .chain(&top.ctx.perms)
        .copied()
        .filter(|&m| g.perm(m).on_bf && g.perm(m).owner == q)
        .collect();
    let mut sim = g.clone();
    for p in 0..sim.players.len() {
        let p = PlayerId(p as u8);
        if super::is_human(&sim, p) {
            sim = super::as_if(&sim, p);
        }
    }
    sim.stack.retain(|x| x.id != top.id);
    // (a question it asks on the way ends the trial: what has happened by then is what counts)
    let _ = engine::cast::resolve(&mut sim, top.controller, card, &top.ctx, "copy")
        .and_then(|()| engine::life::check_state(&mut sim));
    !sim.player(q).alive || aimed.iter().any(|&m| !sim.perm(m).on_bf)
}

/// A Rings of Brighthearth copy of the person's ability has resolved (its caller applied it) and the original is still to
/// resolve: the person gets priority first, e.g. to tap Basalt Monolith for mana again before the original untaps it.
/// Skipped in a run of many activations (`stack::with_rings_auto`).
pub fn copies_priority(g: &mut Game, p: PlayerId, what: &str) -> Res {
    if !super::is_human(g, p) || crate::engine::stack::rings_auto_set() {
        return Ok(());
    }
    respond(g, p, &format!("The copy of {what} has resolved; the original is still to resolve"), None, Some(p))
}

/// practice mode: the caster gets priority on their own instant or sorcery when they hold a card that copies it and
/// they could cast it (Python's `engine._copy_window`)
pub fn copy_window(g: &Game, p: PlayerId, c: Option<CardId>) -> bool {
    let Some(c) = c else { return false };
    let d = g.db.get(c);
    (d.instant || d.sorcery)
        && super::is_human(g, p)
        && (g.player(p).hand.iter().any(|&x| cards::copy_card(g, x) && cast_usable(g, p, x))
            || abilities::copier_ready(g, p))
}

/// q (the person) has priority in a step of the turn, when their auto-pass setting stops there: with 'all', every
/// step; otherwise when attacked, at the end of each other player's turn, and in the declare blockers step of a
/// combat they're in when they could do something (Python's `step_priority`)
pub fn step_priority(g: &mut Game, q: PlayerId, step: &str, defender: Option<PlayerId>, attackers: &[PermId]) -> Res {
    let Some(a) = g.active else { return Ok(()) };
    let mode = autopass(g, q);
    if mode != "all" {
        let stop = match step {
            "end" => a != q || crate::impls::near_death::person_end_stop(g, q),
            "attackers" => Some(q) == defender,
            "blockers" => (q == a || Some(q) == defender) && can_act(g, q)?,
            "first_strike" => can_act(g, q)?, // between the combat damage steps (CR 510.3)
            _ => false,
        };
        if !stop {
            return Ok(());
        }
    }
    let prompt = if step == "end" {
        if a == q { "End of your turn".to_string() } else { format!("End of {}'s turn", name_of(g, a)) }
    } else if step == "attackers" && Some(q) == defender {
        let power: i32 = attackers.iter().map(|&m| epow(g, m)).ssum();
        format!("{} attacks you with {} creature(s) ({} power)", name_of(g, a), attackers.len(), power)
    } else {
        let sn = match step {
            "upkeep" => "upkeep",
            "draw" => "draw step",
            "combat" => "beginning of combat",
            "attackers" => "declare attackers step",
            "blockers" => "declare blockers step",
            "first_strike" => "first-strike damage step",
            "end" => "end step",
            other => other,
        };
        format!("{} {sn}", if a == q { "Your".to_string() } else { format!("{}'s", name_of(g, a)) })
    };
    respond(g, q, &prompt, None, None)
}

/// priority before a combo's loop is carried out as a shortcut (CR 732.2a): asked whenever q could do something
pub fn loop_priority(g: &mut Game, q: PlayerId) -> Res {
    if g.over || (autopass(g, q) != "all" && !can_act(g, q)?) {
        return Ok(());
    }
    let Some(a) = g.active else { return Ok(()) };
    let whose = if a == q { "Your".to_string() } else { format!("{}'s", name_of(g, a)) };
    respond(g, q, &format!("{whose} combo loop is about to be carried out"), None, None)
}

/// anything q could do at instant speed now: an instant or flash card they can afford, or an ability
pub fn can_act(g: &mut Game, q: PlayerId) -> Res<bool> {
    if can_respond(g, q) {
        return Ok(true);
    }
    g.responding += 1; // instant speed: sorcery-speed abilities aren't offered
    let r = !ability_offers(g, q, false).is_empty();
    g.responding -= 1;
    Ok(r)
}

/// q's abilities of permanents and lands usable now, as (land, permanent, label); all of them, or the first
fn ability_offers(g: &mut Game, q: PlayerId, all: bool) -> Vec<(u8, u32, String)> {
    let mut out = vec![];
    if engine::cast::split_second_up(g) {
        // split second: no ability that isn't a mana ability; turning a face-down permanent up is a special action
        for m in g.player(q).perms.clone() {
            if crate::impls::bulk_white::is_face_down(g, m) && !g.perm(m).phased {
                let up = cards::abilities(g, q, m).unwrap_or_default().into_iter();
                out.extend(up.map(|a| (ABILITY, m.0, a.label)));
            }
        }
        return out;
    }
    for m in g.player(q).perms.clone() {
        let x = g.perm(m);
        if x.phased || x.cd.is_none() {
            continue;
        }
        if x.cd.is_some_and(|c| &*g.db.get(c).name == crate::impls::eldrazi_core::DISTORTION) {
            continue; // usable only with a spell to target (`can_respond`)
        }
        let tapped = x.tapped;
        let mut labels: Vec<String> = abilities::permanent_abilities(g, q, m).into_iter().map(|a| a.label).collect();
        labels.extend(cards::abilities(g, q, m).unwrap_or_default().into_iter().map(|a| a.label));
        // a tapped permanent's {T} abilities don't count
        out.extend(labels.into_iter().filter(|l| !(tapped && l.contains("{T}"))).map(|l| (ABILITY, m.0, l)));
        if !all && !out.is_empty() {
            return out;
        }
    }
    for l in g.player(q).lands.clone() {
        let labels: Vec<String> = abilities::land_abilities(g, q, l).into_iter().map(|a| a.label).collect();
        let tapped = g.perm(l).tapped;
        out.extend(labels.into_iter().filter(|x| !(tapped && x.contains("{T}"))).map(|x| (ABILITY, l.0, x)));
        if !all && !out.is_empty() {
            return out;
        }
    }
    out
}

/// does q hold anything to do at instant speed right now (an instant or flash card they can afford, an ability
/// counter)?
pub fn can_respond(g: &Game, q: PlayerId) -> bool {
    !card_offers(g, q, false).is_empty()
}

/// everything q could do at instant speed now (the menu of a priority stop)
fn responses(g: &mut Game, q: PlayerId, all: bool) -> Vec<(u8, u32, String)> {
    let mut out = card_offers(g, q, all);
    out.extend(ability_offers(g, q, all));
    out
}

const COUNTER: u8 = 0;
const ABILITY: u8 = 1;
const OTHER: u8 = 2;
/// an activated ability of a card in their graveyard
const GY_ABILITY: u8 = 3;
/// (a card's entry is `CARD + Zone`, a card in hand's also carries which of its uses are open)
const CARD: u8 = 8;

/// `can_respond`'s answers, as (kind, card or permanent, nothing): all of them, or the first
fn card_offers(g: &Game, q: PlayerId, all: bool) -> Vec<(u8, u32, String)> {
    let mut out: Vec<(u8, u32, String)> = vec![];
    let add = |out: &mut Vec<(u8, u32, String)>, kind: u8, id: u32| {
        out.push((kind, id, String::new()));
        !all
    };
    let pl = g.player(q);
    // a counterspell on top of the library (Mystic Forge) or one the graveyard lets q cast (--- gycast P2c: a mark,
    // Vohar, the Strip, Yawgmoth's Will)
    for c in engine::stack::counter_on_top(g, q)
        .into_iter()
        .chain(engine::gycast::gy_counters(g, q).into_iter().map(|x| x.0))
    {
        if can_counter_now(g, q, c) && add(&mut out, COUNTER, c.0 as u32) {
            return out;
        }
    }
    let hand = pl.hand.iter().map(|&c| (c, Zone::Hand));
    let gy = pl.gy.iter().map(|&c| (c, Zone::Gy));
    let free = super::gaps_c::exile_playable(g, q).into_iter().map(|(c, _)| (c, Zone::Exile));
    let warped = crate::impls::generic_paths::warped_in_exile(g, q).into_iter().map(|c| (c, Zone::Warp));
    let commanders = pl.cmds_in_zone().map(|c| (c, Zone::Cmd));
    for (c, zone) in hand.chain(gy).chain(free).chain(warped).chain(commanders) {
        let uses = match zone {
            // (each use of a card in hand by itself: a new one is a change)
            Zone::Hand if all => hand_uses(g, q, c),
            _ => u8::from(card_usable(g, q, c, zone)),
        };
        if uses != 0 && add(&mut out, CARD + zone as u8, c.0 as u32 | u32::from(uses) << 24) {
            return out;
        }
    }
    if engine::cast::split_second_up(g) {
        return out; // what follows are activated abilities
    }
    // an ability of a card in their graveyard, with mana for the cheapest of them ({1} and a colour). It is no cast
    // of the card, so it is asked apart from `card_usable`
    let have = engine::mana::total_mana(g, q, false) + pl.mana.spell() + pl.pool.total();
    if have >= 2 && pl.gy.iter().any(|&c| super::alt::gy_hook(g, c)) {
        let mut sim = super::as_if(g, q);
        for &c in &pl.gy {
            for (_, o) in super::alt::gy_alts(&mut sim, q, c).unwrap_or_default() {
                if super::alt::use_of(&o).is_some_and(crate::hooks::CardUse::activated) {
                    out.push((GY_ABILITY, c.0 as u32, o.label));
                    if !all {
                        return out;
                    }
                }
            }
        }
    }
    if !crate::impls::eldrazi_core::distortion_targets(g, q).is_empty() {
        // Kozilek, the Great Distortion: a card in hand with the mana value of a spell on the stack
        if add(&mut out, OTHER, 0) {
            return out;
        }
    }
    if !abilities::stormtamer_targets(g, q).is_empty()
        && g.player(q).perms.iter().any(|&m| {
            let x = g.perm(m);
            x.cd.is_some_and(|c| &*g.db.get(c).name == abilities::STORMTAMER)
                && !x.phased
                && !x.neutered
                && !crate::cardcode::ability_locked(g, m, q)
                && mana::could_pay(g, q, 0, "U")
        })
    {
        // Siren Stormtamer: something on the stack targets them or their creature
        if add(&mut out, OTHER, 1) {
            return out;
        }
    }
    // Azorius Guildmage: {2}{W} taps a creature (itself if need be), {2}{U} counters an activated ability on the stack.
    // (Tidebinder on the battlefield has nothing left to do: its ability is its enters trigger)
    let ability = g.stack.iter().any(|x| x.kind == crate::state::StackKind::Ability);
    for &m in &g.player(q).perms {
        let x = g.perm(m);
        if x.cd.is_some_and(|c| &*g.db.get(c).name == "Azorius Guildmage")
            && !x.phased
            && !x.neutered
            && !crate::cardcode::ability_locked(g, m, q)
            && (mana::could_pay(g, q, 2, "W") || (ability && mana::could_pay(g, q, 2, "U")))
            && add(&mut out, OTHER, 2 + m.0)
        {
            return out;
        }
    }
    out
}

/// where the card of a priority stop is
#[derive(Clone, Copy, PartialEq)]
enum Zone {
    Hand,
    Gy,
    /// exiled, and q may play it without paying its mana cost
    Exile,
    /// exiled by warp: castable again for its mana cost
    Warp,
    Cmd,
}

/// can q do something with the card c now: at this speed, at a target that is there, for a price they could pay. The one
/// question every priority stop asks of a card (the top of the library is `counter_on_top`, and the permanents'
/// abilities `can_act`)
fn card_usable(g: &Game, q: PlayerId, c: CardId, zone: Zone) -> bool {
    let d = g.db.get(c);
    let counter = d.tag(Tag::Ctr) && !d.creature;
    // a spell at instant speed that has what it needs (a counterspell, a redirect and protection ask for themselves)
    let ready = |from: &str| {
        !d.land && !engine::values::silenced(g, q) && legal::instant_speed(g, q, c) && has_target(g, q, c, from)
    };
    match zone {
        Zone::Hand => hand_usable(g, q, c),
        // (a counterspell from the graveyard: `gy_counters` above)
        Zone::Gy if counter => false,
        Zone::Gy => {
            let priced = legal::gy_mode(g, q, c)
                .is_some_and(|(_, gn, pips)| ready("gy") && mana::could_pay_card(g, q, c, gn, &pips));
            (priced && legal::check_cast_gy_unpriced(g, q, c).is_none())
                || (legal::instant_speed(g, q, c) && hook_ready(g, q, c, super::alt::gy_hook, super::alt::gy_alts))
        }
        // a card with a route of its own: what that route would do with it in hand, the mana cost waived (`cast_waived`)
        Zone::Exile if own_route(g, c) => {
            let Some(owner) = super::gaps_c::exile_permits(g, q, c) else { return false };
            let mut sim = super::as_if(g, q);
            sim.player_mut(owner).exile.take(c);
            sim.player_mut(q).hand.push(c);
            sim.waived = Some((q, c));
            !engine::values::silenced(g, q)
                && cast::castable(g, q, c, "exile")
                && engine::altcost::tax_payable(g, q, c)
                && cast_usable(&sim, q, c)
        }
        Zone::Exile if counter => {
            counter_cands(g, q, c).iter().any(|it| it.controller != q)
                && engine::stack::additional_counter_cost_ok(g, q, c)
                && !engine::values::silenced(g, q)
                && cast::castable(g, q, c, "exile")
                && tax_reachable(g, q, c)
        }
        Zone::Exile => ready("exile") && tax_reachable(g, q, c),
        Zone::Warp => {
            let (gn, pips) = legal::base_cost(g, q, c);
            ready("exile") && mana::could_pay_card(g, q, c, gn, &pips)
        }
        Zone::Cmd => {
            let (gn, pips) = legal::base_cost(g, q, c);
            ready("cmd") && mana::could_pay_card(g, q, c, gn, &pips)
        }
    }
}

fn hand_usable(g: &Game, q: PlayerId, c: CardId) -> bool {
    // a channel or cycling ability, or a play the card's own code offers
    super::cards::hand_ability_ready(g, q, c)
        || crate::impls::discard_engine::cycle_ready(g, q, c)
        || own_play_ready(g, q, c)
        || cast_usable(g, q, c)
}

fn own_play_ready(g: &Game, q: PlayerId, c: CardId) -> bool {
    !super::cards::hand_listed(g, c) && hook_ready(g, q, c, super::alt::hand_hook, super::alt::hand_alts)
}

/// which uses of the card c in their hand q could make now, a bit each
fn hand_uses(g: &Game, q: PlayerId, c: CardId) -> u8 {
    u8::from(super::cards::hand_ability_ready(g, q, c))
        | u8::from(crate::impls::discard_engine::cycle_ready(g, q, c)) << 1
        | u8::from(own_play_ready(g, q, c)) << 2
        | u8::from(cast_usable(g, q, c)) << 3
}

/// could q cast the card c in their hand as a response now
fn cast_usable(g: &Game, q: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    if engine::values::silenced(g, q) || engine::cast::split_second_up(g) {
        return false; // Conqueror's Flail, split second
    }
    if super::modes::handles(g, c) {
        return super::modes::usable_in_response(g, q, c);
    }
    if d.tag(Tag::Ctr) && !d.creature {
        // a legal target they can pay for, or (Mystic Confluence) a mode that needs none
        return can_counter_now(g, q, c) || confluence_ready(g, q, c);
    }
    if matches!(&*d.name, super::redirect::COMMANDEER | super::redirect::MISDIRECTION | super::redirect::IMPS) {
        return can_redirect_now(g, q, c);
    }
    if matches!(&*d.name, super::redirect::REDIRECT_LIGHTNING | super::redirect::BOLT_BEND) {
        let (gn, pips) = legal::base_cost(g, q, c);
        return !super::redirect::bend_items(g).is_empty() && mana::could_pay_card(g, q, c, gn, &pips);
    }
    if d.land {
        return false;
    }
    // a spell cast for its alternative cost against a spell on the stack
    let against = d.instant
        && g.stack.iter().filter_map(|it| it.card).any(|s| engine::altcost::open(g, q, c, Some(s)))
        && alt_reachable(g, q, c);
    let flare = !cards::flare_fodder(g, q, c).is_empty()
        || (&*d.name == "Flare of Fortitude" && legal::spell_alt_label(g, q, c).is_some());
    (against || (legal::instant_speed(g, q, c) && (flare || spell_payable(g, q, c)))) && has_target(g, q, c, "hand")
}

/// the spell c has what it needs to be cast besides its price: a legal target, another cost, no permanent against it
fn has_target(g: &Game, q: PlayerId, c: CardId, from: &str) -> bool {
    match &*g.db.get(c).name {
        "Return the Favor" => !cards::favor_copies(g).is_empty() || !cards::retargetable_spells(g).is_empty(),
        "Twincast" | "Flare of Duplication" => !cards::copyable_spells(g).is_empty(),
        super::protect::SWAT => !super::protect::swat_items(g).is_empty(),
        super::protect::NOTW => !super::protect::notw_items(g, q).is_empty(),
        _ => legal::cast_blocked(&mut super::as_if(g, q), q, c, from).is_none(),
    }
}

/// the menu offers q a play of the card's own code, once they have made the mana for it
fn hook_ready<T>(
    g: &Game,
    q: PlayerId,
    c: CardId,
    hook: fn(&Game, CardId) -> bool,
    offers: fn(&mut Game, PlayerId, CardId) -> Res<Vec<T>>,
) -> bool {
    if !hook(g, c) {
        return false;
    }
    let any = |sim: &mut Game| offers(sim, q, c).is_ok_and(|o| !o.is_empty());
    // within reach of what is untapped: still as a person, who is offered what an AI would not take
    let mut reach = super::as_if(g, q);
    reach.reach = Some(q);
    if !any(&mut reach) {
        return false;
    }
    // and offered to a person holding the mana
    let mut rich = super::as_if(g, q);
    rich.player_mut(q).pool.m[6] += 30;
    any(&mut rich)
}

/// could q cast counterspell c at a spell of someone else's now: a legal target, and the cost payable by tapping (or
/// an alternative cost)
pub(super) fn can_counter_now(g: &Game, q: PlayerId, c: CardId) -> bool {
    if engine::values::silenced(g, q) || engine::cast::split_second_up(g) {
        return false;
    }
    let mana_only = !g.player(q).hand.contains(&c)
        && engine::gycast::counter_permission(g, q, c).as_ref().is_some_and(engine::gycast::counter_mana_only);
    counter_cands(g, q, c).iter().any(|it| {
        it.controller != q
            && it.card.is_some_and(|s| {
                if legal::counter_barred(g, q, c, s, Some(it)).is_some() {
                    return false;
                }
                let (gn, pips) = stack::counter_cost(g, c, Some(s), Some(q)).parts();
                mana::could_pay_card(g, q, c, gn, &pips)
                    || (!mana_only && stack::counter_alt_open(g, q, c, Some(s)).is_some() && tax_reachable(g, q, c))
            })
    })
}

/// could q cast Commandeer or Misdirection now: a spell it can act on, and the cost payable
fn can_redirect_now(g: &Game, q: PlayerId, c: CardId) -> bool {
    let commandeer = &*g.db.get(c).name == super::redirect::COMMANDEER;
    let target = |it: &StackItem| {
        it.kind == StackKind::Spell
            && !it.countered
            && it.card.is_some_and(|s| {
                if commandeer {
                    it.controller != q && !g.db.get(s).creature
                } else {
                    super::redirect::single_target(g, it)
                }
            })
    };
    if !g.stack.iter().any(target) || super::modes::may_cast(g, q, c).is_some() {
        return false;
    }
    let (gn, pips) = legal::base_cost(g, q, c);
    mana::could_pay_card(g, q, c, gn, &pips) || (engine::altcost::open(g, q, c, None) && alt_reachable(g, q, c))
}

/// could q come up with the mana c's alternative cost asks, taxes and all (`altcost::total`)
fn alt_reachable(g: &Game, q: PlayerId, c: CardId) -> bool {
    let (gn, pips) = engine::altcost::total(g, q, c).parts();
    (gn == 0 && pips.is_empty()) || mana::could_pay_card(g, q, c, gn, &pips)
}

/// could q come up with the taxes on casting c for no mana of its own
fn tax_reachable(g: &Game, q: PlayerId, c: CardId) -> bool {
    let t = engine::altcost::tax(g, q, c);
    t == 0 || mana::could_pay_card(g, q, c, t, "")
}

/// could q pay for the instant or flash spell c (not a counterspell or a modal card) some way: its mana with the taxes,
/// life for its Phyrexian symbols, or its alternative cost
fn spell_payable(g: &Game, q: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    // Solitude's evoke: a white card instead of the mana
    if &*d.name == "Solitude" && crate::impls::rules2::evoke_ready(g, q, c) {
        return tax_reachable(g, q, c);
    }
    let (mut gn, pips) = legal::base_cost(g, q, c);
    if &*d.name == super::protect::NOTW {
        // {7} less against a spell aimed at a creature of theirs with power 7 or more
        return super::protect::notw_items(g, q)
            .into_iter()
            .any(|(id, _, t)| mana::could_pay_card(g, q, c, super::protect::notw_cost(g, id, t), ""));
    }
    if &*d.name == "Return the Favor" {
        gn += 1; // spree: a mode costs {1}
    }
    if mana::could_pay_card(g, q, c, gn, &pips) {
        return true;
    }
    // a symbol 2 life may pay ({U/P}, a {B} under K'rrik, Defiler of Dreams): every mix of mana and life
    let phy = legal::life_symbols(g, q, c, &pips);
    if engine::mana::symbol_payments(g, q, c, gn, &pips, &phy, 0)
        .iter()
        .any(|w| mana::could_pay_card(g, q, c, w.generic, &w.pips))
    {
        return true;
    }
    if d.tag(Tag::Snuff) {
        return legal::snuff_alt_open(g, q, c) && tax_reachable(g, q, c);
    }
    let free = d.tag(Tag::Freecmd) && engine::values::commander_out(g, q);
    (free && tax_reachable(g, q, c)) || (engine::altcost::open(g, q, c, None) && alt_reachable(g, q, c))
}

/// Mystic Confluence without a spell to counter: it may still return creatures or draw cards
fn confluence_ready(g: &Game, q: PlayerId, c: CardId) -> bool {
    if g.db.get(c).name.as_ref() != super::confluence::NAME || super::modes::may_cast(g, q, c).is_some() {
        return false;
    }
    let (gn, pips) = legal::base_cost(g, q, c);
    mana::could_pay_card(g, q, c, gn, &pips)
}

/// q (the person) has priority in response to something (a spell on the stack, attackers, the end of a turn). They
/// may tap mana, cast instants and flash spells (a counterspell goes on the stack aimed at a spell there), use
/// instant-speed abilities, or pass. Returns once they pass, or once something they did went on the stack (it has
/// resolved by then, after its own round of priority)
pub fn respond(g: &mut Game, q: PlayerId, prompt: &str, spell: Option<CardId>, caster: Option<PlayerId>) -> Res {
    g.responding += 1; // something is waiting to resolve: no sorcery-speed play
    let r = respond_loop(g, q, prompt, spell, caster);
    g.responding = g.responding.saturating_sub(1);
    r
}

fn respond_loop(g: &mut Game, q: PlayerId, prompt: &str, spell: Option<CardId>, caster: Option<PlayerId>) -> Res {
    let Some(h) = human_of(g, q) else { return Ok(()) };
    // who gets priority on it, in turn order after the caster
    let order: Vec<Value> = match caster {
        Some(c) => g
            .after(c)
            .filter(|&x| g.player(x).alive)
            .map(|x| json!({ "key": &*g.player(x).key, "name": name_of(g, x) }))
            .collect(),
        None => vec![],
    };
    while !g.over && g.player(q).alive {
        let stack = if !g.stack.is_empty() {
            stack_view(g)
        } else if let Some(s) = spell {
            vec![json!({ "name": card_name(g, s) })]
        } else {
            vec![]
        };
        let req = Request {
            kind: intern("priority"),
            prompt: format!("{prompt}. You have priority"),
            choices: vec![],
            data: json!({
                "stack": stack,
                "order": order,
                "caster": caster.map(|c| name_of(g, c)),
            }),
        };
        // a closed or rewound session answers Cancel: unwind the game (Python's ask raises Cancelled); treating it as an
        // unknown action looped forever, telling "invalid" each time
        let ans = h.ask(g, q, req);
        if ans == Answer::Cancel {
            return Err(Stop::Cancelled);
        }
        let act = action_of(ans);
        if do_of(&act) == "pass" {
            return Ok(());
        }
        let n = g.stack_pushes;
        if do_of(&act) == "cast" && !g.stack.is_empty() {
            let answered = match act.get("zone").and_then(Value::as_str) {
                // an exiled card played free this turn (Urza's {5}, Triple Triad), by the route it has from the hand
                Some("ex") => {
                    let c = act.get("card").and_then(Value::as_u64).map(|i| CardId(i as u16));
                    match c.filter(|&c| g.players.iter().any(|x| x.exile.contains(&c))) {
                        Some(c) if own_route(g, c) => Some(cast_waived(g, q, c, |g| respond_card(g, q, c))?),
                        // any other counterspell goes on the stack at a spell
                        Some(c) if g.db.get(c).tag(Tag::Ctr) => Some(match cast_counterspell_free(g, q, c)? {
                            Some(why) => Response::Refused(why),
                            None => Response::Done,
                        }),
                        _ => None,
                    }
                }
                Some("cmd" | "gy" | "warp") => None,
                _ => match hand_card(g, q, &act) {
                    Some(c) if own_route(g, c) || g.db.get(c).tag(Tag::Ctr) => Some(respond_card(g, q, c)?),
                    _ => None,
                },
            };
            match answered {
                Some(Response::Done) => return Ok(()),
                Some(Response::Refused(why)) => {
                    tell_invalid(&h, q, &why);
                    continue;
                }
                Some(Response::Again) => continue,
                None => {}
            }
        }
        if let Some(why) = apply(g, q, &act)? {
            tell_invalid(&h, q, &why);
        }
        if g.stack_pushes != n && !g.stack.is_empty() {
            return Ok(()); // it went on the stack and resolved
        }
    }
    Ok(())
}

/// what a response cast through its own route left to do
enum Response {
    /// it went on the stack and resolved: the person has passed
    Done,
    /// ask them again
    Again,
    Refused(String),
}

/// is c cast through code of its own, not `apply`: protection and redirects the AI plays through its card code
/// (`human::protect`, `human::redirect`), modal cards (`human::modes`), copy effects (`human::cards`)
fn own_route(g: &Game, c: CardId) -> bool {
    matches!(
        card_name(g, c).as_str(),
        super::protect::NOTW
            | super::protect::SWAT
            | super::redirect::MISDIRECTION
            | super::redirect::IMPS
            | super::redirect::COMMANDEER
            | super::redirect::REDIRECT_LIGHTNING
            | super::redirect::BOLT_BEND
    ) || super::modes::handles(g, c)
        || cards::copy_card(g, c)
}

/// q casts the card c in hand in response, by its own route (`own_route`) or as a counterspell
fn respond_card(g: &mut Game, q: PlayerId, c: CardId) -> Res<Response> {
    let n = g.stack_pushes;
    let done = |why: Option<String>| why.map_or(Response::Done, Response::Refused);
    Ok(match card_name(g, c).as_str() {
        super::protect::NOTW => done(super::protect::not_of_this_world(g, q, c)?),
        super::protect::SWAT => done(super::protect::deflecting_swat(g, q, c)?),
        super::redirect::MISDIRECTION | super::redirect::IMPS => done(super::redirect::misdirection(g, q, c)?),
        super::redirect::COMMANDEER => done(super::redirect::commandeer(g, q, c)?),
        super::redirect::REDIRECT_LIGHTNING | super::redirect::BOLT_BEND => done(super::redirect::bend(g, q, c)?),
        _ if super::modes::handles(g, c) => match super::modes::play(g, q, c)? {
            Some(why) => Response::Refused(why),
            None if g.stack_pushes != n => Response::Done, // it went on the stack and resolved
            None => Response::Again,
        },
        _ if g.db.get(c).tag(Tag::Ctr) => done(cast_counterspell(g, q, c)?),
        // Return the Favor, Dualcaster Mage: copy a spell
        name => {
            if g.stack.is_empty() {
                return Ok(Response::Again);
            }
            let mut why = if name != "Return the Favor" { legal::check_cast(g, q, c, "hand") } else { None };
            if why.is_none() {
                why = cards::copy_in_response(g, q, c)?;
            }
            why.map_or(Response::Again, Response::Refused)
        }
    })
}

/// q casts c from exile without paying its mana cost (`gaps_c::exile_permits`) by the route the card has from the hand:
/// it is in their hand while `route` runs, its mana cost waived (`Game::waived`); not cast, it goes back to exile. A card
/// of another player ends in that player's zones.
fn cast_waived(g: &mut Game, q: PlayerId, c: CardId, route: impl FnOnce(&mut Game) -> Res<Response>) -> Res<Response> {
    if let Some(why) = legal::check_cast_exile(g, q, c) {
        return Ok(Response::Refused(why));
    }
    let Some(owner) = super::gaps_c::exile_permits(g, q, c) else {
        return Ok(Response::Refused(format!("You can't cast {} from exile right now.", card_name(g, c))));
    };
    if !engine::altcost::tax_payable(g, q, c) {
        return Ok(Response::Refused(format!("Can't pay the extra cost of casting {}.", card_name(g, c))));
    }
    let copies = |v: &[CardId]| v.iter().filter(|&&x| x == c).count();
    let (gy, exiled, lib) = {
        let pl = g.player(q);
        (copies(&pl.gy), copies(&pl.exile), copies(&pl.library))
    };
    g.player_mut(owner).exile.take(c);
    g.player_mut(q).hand.push(c);
    let lent = lend(g, q, c, owner);
    let before = g.waived.replace((q, c));
    // every cast path records the card in `cast_names`: taken out for the route and put back where it was, that says
    // whether it was cast. (Where it is does not: it may be back in hand since, Reprieve)
    let had = g.player(q).cast_names.get_index_of(&c);
    g.player_mut(q).cast_names.shift_remove(&c);
    let answered = route(g);
    g.waived = before;
    let cast = g.player(q).cast_names.contains(&c);
    if let Some(i) = had {
        let names = &mut g.player_mut(q).cast_names;
        names.shift_remove(&c);
        names.shift_insert(i.min(names.len()), c);
    }
    if lent {
        g.player_mut(q).stolen.shift_remove(&c); // (a cast has taken it: the spell carries its owner)
    }
    if !cast {
        // not cast after all
        if let Some(i) = g.player(q).hand.iter().rposition(|&x| x == c) {
            g.player_mut(q).hand.remove(i);
            g.player_mut(owner).exile.push(c);
        }
        return answered;
    }
    permission_used(g, q, c);
    if owner != q {
        // still theirs: from wherever it went among q's cards to the same place among the owner's
        if copies(&g.player(q).gy) > gy
            && let Some(i) = g.player(q).gy.iter().rposition(|&x| x == c)
        {
            g.player_mut(q).gy.remove(i);
            g.player_mut(owner).gy.push(c);
        } else if copies(&g.player(q).exile) > exiled && g.player_mut(q).exile.take(c) {
            g.player_mut(owner).exile.push(c);
        } else if copies(&g.player(q).library) > lib
            && let Some(i) = g.player(q).library.iter().rposition(|&x| x == c)
        {
            g.player_mut(q).library.remove(i);
            g.player_mut(owner).library.push(c);
        }
    }
    answered
}

/// q holds `owner`'s card c out of exile to cast it: it stays theirs. The cast reads `stolen` and gives the spell that
/// owner (`Ctx::owner`), so a permanent enters as theirs and the card goes to their zones. True: noted here
fn lend(g: &mut Game, q: PlayerId, c: CardId, owner: PlayerId) -> bool {
    let new = owner != q && !g.player(q).stolen.contains_key(&c);
    if new {
        g.player_mut(q).stolen.insert(c, owner);
    }
    new
}

/// q has cast the exiled card c under a permission (Urza's, Triple Triad's, a Dauthi Voidwalker's): the permission was
/// for that object. Exiled again it is a new one, and needs a permission of its own
fn permission_used(g: &mut Game, q: PlayerId, c: CardId) {
    if let Some(i) = g.player(q).free_play.iter().position(|&x| x == c) {
        g.player_mut(q).free_play.remove(i);
        return;
    }
    for x in g.perms.iter_mut().filter(|x| x.owner == q) {
        if let Some(Val::List(v)) = x.data.get(DataKey::Dauthi)
            && let Some(i) = v.iter().position(|y| *y == Val::Card(c))
        {
            let mut left = v.clone();
            left.remove(i);
            x.data.set(DataKey::Dauthi, Val::List(left));
            return; // one cast uses one permission: another Voidwalker's is for another card
        }
    }
}

/// q casts counterspell c at a spell on the stack (the top one, or one they pick when there are several it can
/// counter). None, or why not
pub fn cast_counterspell(g: &mut Game, q: PlayerId, c: CardId) -> Res<Option<String>> {
    if card_name(g, c) == super::confluence::NAME {
        // Mystic Confluence: the three modes first; with no counter mode it is cast as a plain spell
        let Some(m) = super::confluence::modes(g, q, true)? else { return Ok(Some("Cancelled.".into())) };
        if m.0 == 0 {
            return super::confluence::cast_with(g, q, c, m);
        }
        g.confluence = Some(m);
        let r = cast_counterspell_inner(g, q, c);
        g.confluence = None; // (resolved, countered, or not cast)
        return r;
    }
    super::modes::ask_gift(g, q, c)?; // Bilbo's Gambit
    let r = cast_counterspell_inner(g, q, c);
    g.person_modes = None;
    r
}

/// the spell on the stack counterspell c is cast at: the only one it can counter, or the one the person picks. Err: why
/// there is none (or they cancelled). Mindbreak Trap ("exile any number of target spells") also asks which further
/// spells to exile, any of the others on the stack, theirs included: the third part is those spells' cards
/// the spells on the stack counterspell c could be cast at (newest first)
pub fn counter_cands(g: &Game, q: PlayerId, c: CardId) -> Vec<&StackItem> {
    let trap = card_name(g, c) == "Mindbreak Trap";
    let abilities = card_name(g, c) == "Louisoix's Sacrifice"; // counters activated and triggered abilities too
    g.stack
        .iter()
        .rev()
        .filter(|it| {
            // (a counterspell targets a spell, anyone's, their own included, and one that can't be countered too: its
            // other effects still happen. Not an ability or a trigger, nor a spell already countered, which is gone)
            !it.countered
                && (!trap || stack::trap_exilable(g, it))
                && match it.kind {
                    StackKind::Spell => stack::counter_ok_item(g, q, c, it) || card_name(g, c) == "Pyroblast",
                    _ => abilities,
                }
        })
        .collect()
}

pub(crate) fn counter_target(g: &mut Game, q: PlayerId, c: CardId) -> Res<Result<(u32, CardId, Vec<u32>), String>> {
    let trap = card_name(g, c) == "Mindbreak Trap";
    let cands = counter_cands(g, q, c);
    if cands.is_empty() {
        return Ok(Err(format!("{} can't counter anything on the stack.", card_name(g, c))));
    }
    let mut pick = (cands[0].id, cands[0].card.unwrap());
    let label = |x: &StackItem| format!("{} ({})", card_name(g, x.card.unwrap()), name_of(g, x.controller));
    // (your own spell is asked about even when it is the only one)
    if cands.len() > 1 || cands[0].controller == q {
        let labels: Vec<String> = cands.iter().map(|&x| label(x)).collect();
        let ids: Vec<(u32, CardId)> = cands.iter().map(|x| (x.id, x.card.unwrap())).collect();
        let prompt = format!("{}: {} which spell?", card_name(g, c), if trap { "exile" } else { "counter" });
        let Some(k) = choices::choose(g, q, "target", &prompt, &labels, Some("cancel"), None)? else {
            return Ok(Err("Cancelled.".into()));
        };
        pick = ids[k];
    }
    let mut also = vec![];
    if trap {
        // any number of target spells: the others, one at a time, until the person is done
        let mut left: Vec<&StackItem> = cands.iter().copied().filter(|x| x.id != pick.0).collect();
        while !left.is_empty() {
            let labels: Vec<String> = left.iter().map(|&x| label(x)).collect();
            let prompt = format!("{}: exile another spell? ({} chosen)", card_name(g, c), 1 + also.len());
            let Some(k) = choices::choose(g, q, "target", &prompt, &labels, Some("done"), None)? else { break };
            also.push(left.remove(k).id);
        }
    }
    Ok(Ok((pick.0, pick.1, also)))
}

/// q casts counterspell c, an exiled card they may play free this turn (Urza's {5}, Triple Triad), at a spell on the
/// stack: no mana cost (the cost increases still apply). A card taken from another player's exile goes back to that
/// player's graveyard. None, or why not
pub fn cast_counterspell_free(g: &mut Game, q: PlayerId, c: CardId) -> Res<Option<String>> {
    if let Some(why) = legal::check_cast_exile(g, q, c) {
        return Ok(Some(why));
    }
    let Some(owner) = super::gaps_c::exile_permits(g, q, c) else {
        return Ok(Some(format!("You can't cast {} from exile right now.", card_name(g, c))));
    };
    let (id, _, also) = match counter_target(g, q, c)? {
        Ok(x) => x,
        Err(why) => return Ok(Some(why)),
    };
    // (without its mana cost X is 0, so the Shoal's mana value is even: Void Winnower stops that cast)
    if !winnower_x_ok(g, q, c, 0) && card_name(g, c) == "Disrupting Shoal" {
        return Ok(Some("Void Winnower: your spells can't have an even mana value.".into()));
    }
    if !engine::altcost::tax_payable(g, q, c) {
        return Ok(Some(format!("Can't pay the extra cost of casting {}.", card_name(g, c))));
    }
    // (a tax is not paid for a cast that then fails on another cost: Deprive with no land to return)
    if !stack::additional_counter_cost_ok(g, q, c) {
        return Ok(Some(format!("{} couldn't be cast.", card_name(g, c))));
    }
    if !engine::altcost::pay_tax(g, q, c)?.ok() {
        return Ok(Some(format!("Can't pay the extra cost of casting {}.", card_name(g, c))));
    }
    g.player_mut(owner).exile.take(c);
    g.player_mut(q).hand.push(c);
    let lent = lend(g, q, c, owner);
    // nothing more to pay, and X is 0 without the mana cost (CR 107.3b)
    let x = (card_name(g, c) == "Disrupting Shoal").then_some(0);
    let mark = g.trig_queue.len();
    let cast = stack::cast_counter_spell_paid(g, q, c, id, &also, x, None, mark);
    if lent {
        g.player_mut(q).stolen.shift_remove(&c);
    }
    if !cast? {
        if let Some(i) = g.player(q).hand.iter().position(|&x| x == c) {
            g.player_mut(q).hand.remove(i);
            g.player_mut(owner).exile.push(c); // not cast after all
        }
        return Ok(Some(format!("{} couldn't be cast.", card_name(g, c))));
    }
    permission_used(g, q, c);
    Ok(None)
}

fn cast_counterspell_inner(g: &mut Game, q: PlayerId, c: CardId) -> Res<Option<String>> {
    let (id, spell, also) = match counter_target(g, q, c)? {
        Ok(x) => x,
        Err(why) => return Ok(Some(why)),
    };
    // the spell chosen, not another of the same card, sets the price
    let x = match stack::aimed_at(g, id, None, |g| shoal_x(g, q, c, spell))? {
        Ok(x) => x,
        Err(why) => return Ok(Some(why)),
    };
    cast_counterspell_at(g, q, c, id, spell, also, x)
}

/// Disrupting Shoal's X when it can't simply be the spell's mana value (the usual case, not asked): the person can't
/// pay that, so they may still cast it for any X they can pay, which then counters nothing. None: X = the mana value
fn shoal_x(g: &mut Game, q: PlayerId, c: CardId, spell: CardId) -> Res<Result<Option<i32>, String>> {
    if card_name(g, c) != "Disrupting Shoal" {
        return Ok(Ok(None));
    }
    let price = |g: &Game| {
        let (gn, pips) = stack::counter_cost(g, c, Some(spell), Some(q)).parts();
        mana::card_cost_problem(g, q, c, gn, &pips)
    };
    let pitch = stack::counter_alt_label(g, q, c, Some(spell)).is_some();
    let matching = crate::impls::t6_counters::shoal_pitch(g, q, c, stack::stack_mv(g, spell)).is_some();
    // (under Void Winnower the spell's own mana value may be an X the Shoal can't have)
    let own_ok = winnower_x_ok(g, q, c, stack::stack_mv(g, spell) as i32);
    if (own_ok && price(g).is_none()) || (pitch && matching) {
        return Ok(Ok(None));
    }
    let mut xs = vec![];
    for x in 0..=g.player(q).pool.total() as i32 {
        g.aim_x = Some(x);
        if winnower_x_ok(g, q, c, x) && price(g).is_none() {
            xs.push(x);
        }
    }
    g.aim_x = None;
    if xs.is_empty() {
        return Ok(Ok(None)); // (the refusal below says why)
    }
    let mut labels: Vec<String> = xs.iter().map(|x| format!("X = {x}")).collect();
    if pitch {
        labels.push("exile a blue card instead (X = its mana value)".into());
    }
    let prompt =
        format!("{}: you can't cast it with X = {}. Cast it with which X?", card_name(g, c), stack::stack_mv(g, spell));
    let Some(k) = choices::choose(g, q, "choose", &prompt, &labels, Some("cancel"), None)? else {
        return Ok(Err("Cancelled.".into()));
    };
    Ok(Ok(xs.get(k).copied())) // (past the list: the pitch)
}

fn cast_counterspell_at(
    g: &mut Game,
    q: PlayerId,
    c: CardId,
    id: u32,
    spell: CardId,
    also: Vec<u32>,
    x: Option<i32>,
) -> Res<Option<String>> {
    // (the aim and X are set only while the cast is checked and priced: nothing else happens while they are)
    // (the chosen item, not the topmost with its card)
    let why = stack::aimed_at(g, id, x, |g| match g.stack.iter().find(|s| s.id == id) {
        Some(it) => legal::check_counter_at(g, q, c, it),
        None => legal::check_counter(g, q, c, spell),
    });
    if let Some(why) = why {
        return Ok(Some(why));
    }
    // --- gycast P2c: the permission the card is cast under is fixed before the costs are paid (CR 601.2a): a cost that changes
    // the graveyard (Louisoix's Sacrifice) can't take it away
    let gp = if g.player(q).hand.contains(&c) { None } else { engine::gycast::counter_permission(g, q, c) };
    let (mut gn, mut pips) = stack::aimed_at(g, id, x, |g| stack::counter_cost(g, c, Some(spell), Some(q))).parts();
    // --- gycast P2c: under a flashback mark only the mana cost
    let mana_only = !g.player(q).hand.contains(&c)
        && engine::gycast::counter_permission(g, q, c).as_ref().is_some_and(engine::gycast::counter_mana_only);
    let alt =
        if mana_only { None } else { stack::aimed_at(g, id, x, |g| stack::counter_alt_label(g, q, c, Some(spell))) };
    // "sacrifice a legendary creature or pay {2}" (Louisoix's Sacrifice): the person's choice, before anything is paid
    let mut given = None;
    if let Some(less) = stack::aimed_at(g, id, x, |g| legal::sacrificed_instead(g, q, c))
        && let Some((what, n)) = cast::sac_or_pay(g, c)
    {
        let cands = cast::person_sacrifices(g, q, &what).0;
        let mut labels: Vec<String> = cands.iter().map(|&m| legal::describe_target(g, q, Target::Perm(m))).collect();
        if mana::card_cost_problem(g, q, c, gn, &pips).is_none() {
            labels.push(format!("pay {{{n}}} more"));
        }
        let prompt = format!("{}: sacrifice which {what}, or pay {{{n}}}?", card_name(g, c));
        let Some(k) = choices::choose(g, q, "choose", &prompt, &labels, Some("cancel"), None)? else {
            return Ok(Some("Cancelled.".into()));
        };
        if let Some(&m) = cands.get(k) {
            given = Some(m);
            (gn, pips) = less.parts();
        }
    }
    // Mental Misstep's alternative is itself the 2 life for its symbol; on any other price a symbol may take life
    let misstep = alt.is_some() && g.db.get(c).tag(Tag::Misstep);
    // Disrupting Shoal's mana way has X = the one chosen, else the spell's mana value: under Void Winnower only an odd one
    let barred = card_name(g, c) == "Disrupting Shoal"
        && !winnower_x_ok(g, q, c, x.unwrap_or_else(|| stack::stack_mv(g, spell) as i32));
    let ways = if misstep || barred { vec![] } else { legal::payment_ways(g, q, c, gn, &pips, 0) };
    let can_mana = if misstep { mana::card_cost_problem(g, q, c, gn, &pips).is_none() } else { !ways.is_empty() };
    // with both open, the person chooses (Force of Will: pay {3}{U}{U} or pitch a blue card). Pact of Negation's {0} is
    // its mana cost and the upkeep payment part of its effect: no choice
    let pact = g.db.get(c).tag(Tag::Pact);
    let use_alt = match (&alt, can_mana) {
        (Some(_), true) if pact => true,
        (Some(a), true) => {
            let labels = vec![format!("pay {}", mana::cost_text(gn, &pips)), a.clone()];
            let prompt = format!("{}: how do you pay?", card_name(g, c));
            let Some(k) = choices::choose(g, q, "choose", &prompt, &labels, Some("cancel"), None)? else {
                return Ok(Some("Cancelled.".into()));
            };
            k == 1
        }
        // (life is never paid unasked)
        (Some(a), false) if a.contains("life") => {
            let prompt = format!(
                "{}: your floating mana can't pay its mana cost. Pay life instead, or cancel to make more mana first?",
                card_name(g, c)
            );
            if choices::choose(g, q, "choose", &prompt, std::slice::from_ref(a), Some("cancel"), None)?.is_none() {
                return Ok(Some("Cancelled.".into()));
            }
            true
        }
        (Some(_), false) => true,
        (None, true) => false,
        (None, false) => {
            let why = if barred {
                "Void Winnower: your spells can't have an even mana value.".into()
            } else {
                mana::card_cost_problem(g, q, c, gn, &pips).unwrap_or_default()
            };
            return Ok(Some(format!("Can't cast {}. {why}", card_name(g, c))));
        }
    };
    // the price's symbols: each with its mana or 2 life, as the person chooses
    let mut life = 0;
    if !use_alt && !ways.is_empty() {
        let phy = legal::life_symbols(g, q, c, &pips);
        let Some(k) = mana::ask_way(g, q, &card_name(g, c), &phy, &pips, &ways)? else {
            return Ok(Some("Cancelled.".into()));
        };
        gn = engine::mana::symbol_generic(g, q, c, gn, &pips, &ways[k].1);
        (life, pips) = ways[k].clone();
    }
    // --- gycast P2c: a trigger the payment causes (a pitch's life) waits for the spell to be on the stack (`stack::paying`)
    let mark = g.trig_queue.len();
    let mut x = x; // (a pitch to Disrupting Shoal sets it)
    let paid = stack::paying(g, |g| {
        if use_alt {
            let (paid, pitched) = stack::aimed_at(g, id, x, |g| {
                let paid = stack::pay_counter_alt(g, q, c, Some(spell));
                (paid, g.aim_x)
            });
            if !paid? {
                return Ok(Some(format!("Can't pay {}'s alternative cost.", card_name(g, c))));
            }
            x = pitched;
        } else {
            let prev = g.player_mut(q).pool.spending.replace(Spending::Card(c));
            let why = mana::pay_card_from_pool(g, q, c, gn, &pips);
            g.player_mut(q).pool.spending = prev;
            if let Some(why) = why {
                return Ok(Some(why));
            }
            if life > 0 {
                engine::life::lose_life(g, q, life, Some(q), "other", None)?;
            }
        }
        Ok(None)
    })?;
    if let Some(why) = paid {
        engine::stack::flush_if_idle(g)?;
        return Ok(Some(why));
    }
    if let Some(m) = given {
        // after the mana (601.2g, h): the legend may have made it
        crate::glog!(g, "    {} sacrifices {} to {}", name_of(g, q), perm_name(g, m), card_name(g, c));
        let spent = cast::take_mana_record(g, q);
        zones::die(g, m, "sac")?;
        cast::put_mana_record(g, spent);
    }
    if !stack::cast_counter_spell_paid(g, q, c, id, &also, x, gp, mark)? {
        engine::stack::flush_if_idle(g)?; // a trigger the payment queued is not left waiting
        return Ok(Some(format!("{} couldn't be cast.", card_name(g, c))));
    }
    Ok(None)
}

/// pay the alternative cost `legal::spell_alt_label` offered for spell c (from p's hand). The pitched card is the
/// person's choice; the other slots pay as the AI's do (Baleful Mastery's {1}{B} from the pool). False if not paid
pub(super) fn pay_spell_alt(g: &mut Game, p: PlayerId, c: CardId) -> Res<bool> {
    if g.db.get(c).tag(Tag::Freecmd) && engine::values::commander_out(g, p) {
        return engine::altcost::pay_tax(g, p, c).map(Paid::ok);
    }
    if g.db.get(c).tag(Tag::Snuff) {
        // Snuff Out: 4 life with a Swamp (a person may pay it at 4 life or more); the cost increases still apply.
        // Nothing is paid unless the life can be (a locked life total loses none: the cast would be free)
        if !legal::snuff_alt_open(g, p, c) || !engine::altcost::pay_tax(g, p, c)?.ok() {
            return Ok(false);
        }
        engine::life::lose_life(g, p, 4, Some(p), "life", None)?;
        let name = card_name(g, c);
        crate::glog!(g, "  {} pays 4 life for {name}", name_of(g, p));
        return Ok(true);
    }
    let name = card_name(g, c);
    if name == "Flare of Fortitude" {
        let fodder = crate::impls::t45_winota::flare_sacrifices(g, p);
        let labels: Vec<String> = fodder.iter().map(|&m| g.perm(m).name.to_string()).collect();
        let prompt = "Flare of Fortitude: sacrifice which creature?";
        let Some(k) = choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)? else {
            return Ok(false);
        };
        if !engine::altcost::pay_tax(g, p, c)?.ok() {
            return Ok(false);
        }
        crate::glog!(g, "  {} sacrifices {} to cast {name}", name_of(g, p), labels[k]);
        engine::zones::die(g, fodder[k], "sac")?;
        return Ok(true);
    }
    if matches!(name.as_str(), "Snapback" | "Misdirection" | "Commandeer") {
        let n = if name == "Commandeer" { 2 } else { 1 };
        let mut blues: Vec<CardId> =
            g.player(p).hand.iter().copied().filter(|&x| x != c && stack::blue_card(g, x)).collect();
        if blues.len() < n || !engine::altcost::pay_tax(g, p, c)?.ok() {
            return Ok(false);
        }
        for _ in 0..n {
            let x = cards::pick_blue(g, p, &blues, &name)?;
            blues.retain(|&y| y != x);
            let pl = g.player_mut(p);
            if let Some(i) = pl.hand.iter().position(|&y| y == x) {
                pl.hand.remove(i);
            }
            pl.exile.push(x);
        }
        return Ok(true);
    }
    engine::altcost::pay_alt(g, p, c, None).map(Paid::ok)
}

fn hand_card(g: &Game, p: PlayerId, act: &Value) -> Option<CardId> {
    g.player(p).hand.get(index_of(act, "card")?).copied()
}

/// carry out one action; returns None, or the reason it isn't legal (nothing changes then) (Python's `apply`)
pub fn apply(g: &mut Game, p: PlayerId, act: &Value) -> Res<Option<String>> {
    let d = do_of(act);
    let zone = act.get("zone").and_then(Value::as_str);
    if d == "tap" {
        let src = act.get("source").and_then(Value::as_i64).unwrap_or(-1);
        let colour = act.get("colour").and_then(Value::as_str).and_then(|s| s.chars().next());
        return mana::tap(g, p, src, colour);
    }
    if d == "land" && zone == Some("gy") {
        let Some(c) = index_of(act, "card").and_then(|i| g.player(p).gy.get(i).copied()) else {
            return Ok(Some("There is no such card in your graveyard.".into()));
        };
        if let Some(why) = legal::check_land_gy(g, p, c) {
            return Ok(Some(why));
        }
        let pl = g.player(p);
        // Muldrotha's land for the turn is used only when nothing else lets you play it (Yawgmoth's Will, Crucible)
        if !(pl.yawg && pl.yawg_gy.contains(&c)) && !crate::cardcode::lands_from_gy(g, p) {
            crate::cardcode::muld_mark(g, p, "L")?; // Muldrotha
        }
        let pl = g.player_mut(p);
        let i = pl.gy.iter().position(|&x| x == c).unwrap();
        pl.gy.remove(i);
        turn::play_land_card(g, p, c, "plays from the graveyard")?;
        engine::life::check_state(g)?;
        return Ok(None);
    }
    if d == "cast" && zone == Some("ex") {
        // an exiled card a Dauthi Voidwalker let you play this turn (`card` is the card's id, as `exile_playable` lists)
        let c = act.get("card").and_then(Value::as_u64).map(|i| CardId(i as u16));
        let Some(c) = c.filter(|c| g.players.iter().any(|q| q.exile.contains(c))) else {
            return Ok(Some("There is no such card in exile.".into()));
        };
        if let Some(why) = legal::check_cast_exile(g, p, c) {
            return Ok(Some(why));
        }
        if g.db.get(c).tag(Tag::Ctr) {
            // (the stack is empty here; with a spell on it the response loop casts the counterspell)
            return Ok(Some(format!("{} has nothing to counter right now.", card_name(g, c))));
        }
        if super::modes::handles(g, c) {
            let r =
                cast_waived(g, p, c, |g| Ok(super::modes::play(g, p, c)?.map_or(Response::Done, Response::Refused)))?;
            return Ok(match r {
                Response::Refused(why) => Some(why),
                _ => None,
            });
        }
        return cast(g, p, c, "ex");
    }
    if d == "cast" && zone == Some("warp") {
        // a warped card in your exile, cast for its mana cost on a later turn (`card` is the card's id)
        let c = act.get("card").and_then(Value::as_u64).map(|i| CardId(i as u16));
        let Some(c) = c.filter(|c| g.player(p).exile.contains(c)) else {
            return Ok(Some("There is no such card in your exile.".into()));
        };
        if let Some(why) = legal::check_cast_warp(g, p, c) {
            return Ok(Some(why));
        }
        return cast(g, p, c, "warp");
    }
    if d == "land" && zone == Some("top") {
        // the top card of your library played as a land (Oracle of Mul Daya, Courser of Kruphix, The Reality Chip)
        let Some(c) = g.player(p).library.last().copied() else {
            return Ok(Some("Your library is empty.".into()));
        };
        if let Some(why) = legal::check_land_top(g, p, c) {
            return Ok(Some(why));
        }
        g.player_mut(p).library.pop();
        turn::play_land_card(g, p, c, "plays from the top")?;
        engine::life::check_state(g)?;
        return Ok(None);
    }
    if d == "land" && zone == Some("ex") {
        // an exiled land played as the land drop (Urza's {5}, Triple Triad)
        let c = act.get("card").and_then(Value::as_u64).map(|i| CardId(i as u16));
        let Some(c) = c.filter(|c| g.players.iter().any(|q| q.exile.contains(c))) else {
            return Ok(Some("There is no such card in exile.".into()));
        };
        if let Some(why) = legal::check_land_exile(g, p, c) {
            return Ok(Some(why));
        }
        g.player_mut(p).free_play.retain(|&x| x != c);
        for q in 0..g.players.len() {
            g.players[q].exile.take(c);
        }
        turn::play_land_card(g, p, c, "plays (free)")?;
        engine::life::check_state(g)?;
        return Ok(None);
    }
    if d == "cast" && zone == Some("gy") {
        let Some(c) = index_of(act, "card").and_then(|i| g.player(p).gy.get(i).copied()) else {
            return Ok(Some("There is no such card in your graveyard.".into()));
        };
        if super::alt::gy_hook(g, c) {
            // graveyard abilities the card code keeps for the AI (escape, unearth ...) beside the usual cast
            let alts = super::alt::gy_alts(g, p, c)?;
            if !alts.is_empty() {
                let normal = legal::check_cast_gy(g, p, c).is_none();
                let mut labels: Vec<String> = vec![];
                if normal {
                    labels.push(format!("{}: cast it from your graveyard", card_name(g, c)));
                }
                labels.extend(alts.iter().map(|w| w.0.clone()));
                let k = if labels.len() > 1 {
                    let prompt = format!("{}: which?", card_name(g, c));
                    let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else {
                        return Ok(None);
                    };
                    k
                } else {
                    0
                };
                if normal && k == 0 {
                    return cast(g, p, c, "gy");
                }
                return super::alt::run(g, p, c, &alts[k - usize::from(normal)].1);
            }
        }
        if let Some(why) = legal::check_cast_gy(g, p, c) {
            return Ok(Some(why));
        }
        if g.db.get(c).tag(Tag::Ctr) {
            return cast_counterspell(g, p, c); // --- gycast P2c: a counterspell cast from the graveyard at a spell
        }
        if cards::gy_override(g, c) {
            return cards::cast_from_gy(g, p, c); // graveyard casts the card code keeps for you
        }
        return cast(g, p, c, "gy");
    }
    if d == "land" {
        let Some(c) = hand_card(g, p, act) else {
            return Ok(Some("There is no such card in your hand.".into()));
        };
        if let Some(why) = legal::check_land(g, p, c) {
            return Ok(Some(why));
        }
        let pl = g.player_mut(p);
        let i = pl.hand.iter().position(|&x| x == c).unwrap();
        pl.hand.remove(i);
        crate::engine::zones::played_from_hand(g, p, c); // an exiled copy held in the hand is the one played
        turn::play_land_card(g, p, c, "plays")?;
        engine::life::check_state(g)?;
        return Ok(None);
    }
    if d == "use" {
        if let Some(kind) = act.get("token").and_then(Value::as_str) {
            // a Clue, Food or Blood token (a count on the player, not a permanent)
            return super::tokens::use_token(g, p, kind);
        }
        if act.get("land").is_some() {
            let Some(l) = index_of(act, "land").and_then(|i| g.player(p).lands.get(i).copied()) else {
                return Ok(Some("You don't control that land.".into()));
            };
            return use_land(g, p, l);
        }
        let Some(m) = index_of(act, "perm").and_then(|i| g.player(p).perms.get(i).copied()) else {
            return Ok(Some("You don't control that.".into()));
        };
        return use_perm(g, p, m);
    }
    if d == "cast" {
        let zone = if zone == Some("cmd") { "cmd" } else { "hand" };
        let c = if zone == "cmd" { commander_of(g, p, act) } else { hand_card(g, p, act) };
        let Some(c) = c else { return Ok(Some("There is no such card in your hand.".into())) };
        if zone == "hand" && card_name(g, c) == super::confluence::NAME {
            // Mystic Confluence with nothing to counter: its other modes (an instant: any time you have priority)
            return super::confluence::cast_plain(g, p, c);
        }
        if zone == "cmd"
            && let Some(done) = crate::impls::t6_legends1::derevi_person(g, p, c)?
        {
            return Ok(done);
        }
        if zone == "hand" && super::modes::handles(g, c) {
            return super::modes::play(g, p, c);
        }
        if zone == "hand" && cards::hand_override(g, c) {
            return cards::cast_from_hand(g, p, c);
        }
        if let Some(why) = legal::check_cast(g, p, c, zone) {
            return Ok(Some(why));
        }
        return cast(g, p, c, zone);
    }
    Ok(Some("Unknown action.".into()))
}

// ------------------------------------------------------------------ abilities
/// what an ability of a permanent does
pub enum AbilityKind {
    Equip,
    Extra(abilities::Act<PermId>),
    /// a card-code option the AI would also use
    Hook(Action),
}

/// what p can activate on permanent m now: Equip, and the abilities its card code offers (planeswalker loyalty
/// abilities, Triskelion, Deathrite ...) (Python's `abilities_of`)
pub fn abilities_of(g: &mut Game, p: PlayerId, m: PermId) -> Res<Vec<(String, AbilityKind)>> {
    let mut out = vec![];
    if crate::cardcode::ability_locked(g, m, p) {
        return Ok(out); // Arrest, Pithing Needle, Collector Ouphe ...: its activated abilities can't be activated
    }
    if let Some(n) = legal::equip_cost(g, m) {
        // the cheapest it costs onto any creature of yours (Puresteel Paladin, Auriok Steelshaper ...)
        let least = g
            .player(p)
            .perms
            .iter()
            .filter(|&&x| g.is_creature(x) && !g.perm(x).phased && x != m)
            .filter_map(|&x| legal::equip_cost_to(g, p, m, x))
            .min()
            .unwrap_or(n);
        out.push((
            if least < n {
                format!("Equip {{{n}}} ({{{least}}} onto the right creature)")
            } else {
                format!("Equip {{{n}}}")
            },
            AbilityKind::Equip,
        ));
    }
    let post = if g.active == Some(p) { Some(g.step == Step::Main2) } else { None }; // None: instant-speed only
    for a in abilities::permanent_abilities(g, p, m) {
        out.push((a.label, AbilityKind::Extra(a.act)));
    }
    out.extend(super::karn::perm_abilities(g, p, m).into_iter().map(|a| (a.label, AbilityKind::Extra(a.act))));
    if super::karn::owns_perm(g, m) {
        return Ok(out); // the Karn deck's cards: all listed above (the AI's hook options would show twice)
    }
    out.extend(super::cloud::perm_abilities(g, p, m).into_iter().map(|a| (a.label, AbilityKind::Extra(a.act))));
    if super::cloud::owns_perm(g, m) {
        return Ok(out); // the Cloud deck's cards listed there (the AI's hook options would show twice)
    }
    // the card's compiled abilities (its text, e.g. Wayfarer's Bauble), paid from your pool
    // (a card whose abilities `cards::abilities` lists by the rules, with its choices, is not listed twice)
    if !cards::replaces_dsl(g, m) {
        for (label, idx) in crate::dsl::human_abilities(g, p, m) {
            out.push((label, AbilityKind::Hook(Action::Dsl { src: m, idx })));
        }
    }
    out.extend(cards::marvin_outlets(g, p, m).into_iter().map(|a| (a.label, AbilityKind::Extra(a.act))));
    out.extend(cauldron_abilities(g, p, m, post)?);
    let marvin = perm_name(g, m) == crate::impls::newcards_b::MARVIN;
    if marvin {
        // --- model-gaps-a4: the creatures it borrows from that have a person path: the same questions, Marvin as the source
        out.extend(
            super::model_gaps_a4::marvin_abilities(g, p, m).into_iter().map(|a| (a.label, AbilityKind::Extra(a.act))),
        );
    }
    if let Some(own) = cards::abilities(g, p, m) {
        // your deck's card: its abilities by the rules
        out.extend(own.into_iter().map(|a| (a.label, AbilityKind::Extra(a.act))));
        return Ok(out);
    }
    if !g.hooks.is_empty() {
        for (src, imp) in engine::hooks::hooked(g, Event::Options) {
            if src == m {
                for o in (imp.options.unwrap())(g, src, p, post)? {
                    if marvin && super::model_gaps_a4::replaced_label(&o.label) {
                        continue; // its person path is listed above
                    }
                    if let Some(a) = o.act {
                        out.push((o.label, AbilityKind::Hook(a)));
                    }
                }
            }
        }
    }
    Ok(out)
}

/// Agatha's Soul Cauldron: the activated abilities m gained from the exiled creature cards: each card's own practice
/// entries, else its compiled abilities and card-code options
fn cauldron_abilities(g: &mut Game, p: PlayerId, m: PermId, post: Option<bool>) -> Res<Vec<(String, AbilityKind)>> {
    let mut out = vec![];
    for cd in crate::impls::t6_legends1::donors(g, p, m) {
        let name = g.db.get(cd).name.to_string();
        // the person's entries are found by the card on the permanent: read them from a copy of the game where m is the
        // exiled card (the entries act on m in the real game)
        let mut view = g.clone();
        view.perm_mut(m).cd = Some(cd);
        view.perm_mut(m).name = intern(&name);
        let mut own = abilities::permanent_abilities(&view, p, m);
        own.extend(super::karn::perm_abilities(&view, p, m));
        own.extend(super::cloud::perm_abilities(&view, p, m));
        own.extend(cards::abilities(&view, p, m).unwrap_or_default());
        let listed = !own.is_empty();
        out.extend(own.into_iter().map(|a| (format!("{name} (Cauldron): {}", a.label), AbilityKind::Extra(a.act))));
        if listed {
            continue;
        }
        for (from, idx) in crate::dsl::borrowed_abilities(g, p, m) {
            if from == cd {
                let arg = crate::impls::partials::pack(cd.0 as u32, idx as u32);
                let act = Action::Ability { src: m, f: crate::impls::t6_legends1::granted_go, arg };
                let text = crate::dsl::ability_label(g, p, m, from, idx);
                out.push((format!("{name} (Cauldron): {text}"), AbilityKind::Hook(act)));
            }
        }
        if crate::impls::newcards_b::NOT_ACTIVATED.contains(&name.as_str()) {
            continue;
        }
        if let Some(f) = g.registry.get(cd).and_then(|i| i.options) {
            for o in f(g, m, p, post)? {
                if let Some(a) = o.act {
                    out.push((format!("{name} (Cauldron): {}", o.label), AbilityKind::Hook(a)));
                }
            }
        }
    }
    Ok(out)
}

/// use an ability of your permanent m: its mana is paid as that permanent's (Agatha's Soul Cauldron)
fn use_perm(g: &mut Game, p: PlayerId, m: PermId) -> Res<Option<String>> {
    if !crate::impls::t6_legends1::wild_mana(g, p, m) {
        return use_perm_inner(g, p, m);
    }
    let prev = g.player_mut(p).pool.spending.replace(Spending::Perm(m));
    let r = use_perm_inner(g, p, m);
    g.player_mut(p).pool.spending = prev;
    r
}

fn use_perm_inner(g: &mut Game, p: PlayerId, m: PermId) -> Res<Option<String>> {
    let abil = abilities_of(g, p, m)?;
    let mname = perm_name(g, m);
    if abil.is_empty() {
        return Ok(Some(format!("{mname} has no ability you can activate right now.")));
    }
    let labels: Vec<String> = abil.iter().map(|a| a.0.clone()).collect();
    let Some(k) = choices::choose(g, p, "choose", &format!("{mname}: which ability?"), &labels, Some("cancel"), None)?
    else {
        return Ok(None);
    };
    let (label, kind) = abil.into_iter().nth(k).unwrap();
    mana::for_ability_of(g, p, m, |g| perm_ability(g, p, m, &mname, &label, kind))
}

/// the chosen ability of p's permanent m: what is paid here is paid for it
fn perm_ability(
    g: &mut Game,
    p: PlayerId,
    m: PermId,
    mname: &str,
    label: &str,
    kind: AbilityKind,
) -> Res<Option<String>> {
    match kind {
        AbilityKind::Equip => {
            let cre: Vec<PermId> = g
                .player(p)
                .perms
                .iter()
                .copied()
                .filter(|&x| g.is_creature(x) && !g.perm(x).phased && x != m)
                .collect();
            if cre.is_empty() {
                return Ok(Some("You have no creature to equip.".into()));
            }
            let labels: Vec<String> = cre.iter().map(|&x| legal::describe_target(g, p, Target::Perm(x))).collect();
            let prompt = format!("Equip {mname} onto which creature?");
            let Some(j) = choices::choose(g, p, "target", &prompt, &labels, Some("cancel"), None)? else {
                return Ok(None);
            };
            let t = cre[j];
            if let Some(why) = legal::check_equip(g, p, m, t) {
                return Ok(Some(why));
            }
            if let Some(why) = mana::pay_from_pool(g, p, legal::equip_cost_to(g, p, m, t).unwrap_or(0), "") {
                return Ok(Some(why));
            } // with the discounts
            crate::impls::cloud::note_equip(g, p); // Forge Anew: the first equip of the turn is spent
            crate::glog!(g, "  {} equips {} to {}", name_of(g, p), mname, perm_name(g, t));
            stack::equip_ability(g, p, m, t)?;
            engine::life::check_state(g)?; // (Skullclamp's -1 kills an X/1)
            Ok(None)
        }
        AbilityKind::Extra(f) => crate::impls::noncombat_damage::dealing(g, Some(m), |g| f(g, p, m)),
        AbilityKind::Hook(a) => {
            if !crate::ai::act::perform(g, p, &a)? {
                return Ok(Some(format!("{label}: that can't be done right now.")));
            }
            engine::life::check_state(g)?;
            Ok(None)
        }
    }
}

/// an activated ability of land L (beyond tapping for mana)
pub fn use_land(g: &mut Game, p: PlayerId, l: PermId) -> Res<Option<String>> {
    let lname = card_name(g, g.perm(l).card());
    if crate::cardcode::ability_locked(g, l, p) {
        // Pithing Needle (mana abilities are used by tapping, not here), Arrest, Collector Ouphe ...
        return Ok(Some(format!("{lname}'s activated abilities can't be activated.")));
    }
    let abil = abilities::land_abilities(g, p, l);
    let mut alts = super::alt::land_alts(g, p, l)?; // the land code's own abilities (the AI's hook)
    if abil.is_empty() && alts.is_empty() && !crate::engine::mana::moon_land(g, l) {
        // else the card's compiled abilities (Eye of Ugin's search), paid from your pool
        for (label, idx) in crate::dsl::human_abilities(g, p, l) {
            if matches!(&g.db.get(g.perm(l).card()).abilities[idx as usize],
                crate::dsl::model::Ability::Activated { cost, .. } if cost.discard.is_some() && cost.tap != Some(true))
            {
                continue; // channel: "discard this card" is an ability of the card in hand
            }
            let act = Some(Action::Dsl { src: l, idx });
            alts.push((label.clone(), crate::hooks::Opt { utility: 0.0, label, act }));
        }
    }
    if abil.is_empty() && alts.is_empty() {
        return Ok(Some(format!("{lname} has no ability to activate beyond mana (tap it for mana with tap).")));
    }
    let mut labels: Vec<String> = abil.iter().map(|a| a.label.clone()).collect();
    labels.extend(alts.iter().map(|a| a.0.clone()));
    let Some(k) = choices::choose(g, p, "choose", &format!("{lname}: which ability?"), &labels, Some("cancel"), None)?
    else {
        return Ok(None);
    };
    if k >= abil.len() {
        let cd = g.perm(l).card();
        let alt = &alts[k - abil.len()].1;
        return crate::impls::noncombat_damage::dealing(g, Some(l), |g| super::alt::run(g, p, cd, alt));
    }
    crate::impls::noncombat_damage::dealing(g, Some(l), |g| (abil[k].act)(g, p, l))
}

// ------------------------------------------------------------------ casting
/// Mockingbird: "You may have Mockingbird enter as a copy of any creature on the battlefield with mana value less than
/// or equal to the amount of mana spent to cast Mockingbird". The person picks it as they cast (the AI does the same:
/// `t6_copies::mockingbird_go`); `t6_copies::clone_copy` reads it back from `Ctx::target`.
fn mockingbird_pick(g: &mut Game, p: PlayerId, spent: u32, ctx: &mut Ctx) -> Res {
    let cands: Vec<PermId> = crate::impls::t6_copies::creature_copies(g, p)
        .into_iter()
        .filter(|&m| g.perm(m).cd.is_some() && crate::engine::values::mv_of(g, m) <= spent)
        .collect();
    if cands.is_empty() {
        return Ok(());
    }
    let mut labels: Vec<String> = cands.iter().map(|&m| format!("a copy of {}", perm_name(g, m))).collect();
    labels.push("itself (a 1/1 flying Bird)".into());
    let prompt = format!("Mockingbird enters as (mana value {spent} or less):");
    let k = choices::choose(g, p, "choose", &prompt, &labels, None, None)?.unwrap_or(cands.len());
    ctx.target = cands.get(k).copied();
    Ok(())
}

/// cast card c from zone (its costs from your pool); restricted mana (Secluded Courtyard) may pay for it if it's a
/// creature spell of the named type
pub fn cast(g: &mut Game, p: PlayerId, c: CardId, zone: &str) -> Res<Option<String>> {
    // (haste an earlier, abandoned cast of this card paid for is gone)
    g.haste_cast.take_if(|x| x.0 == c);
    let previous = (g.mana_spent, g.mana_colored);
    let casts = g.player(p).spells_this_turn;
    (g.mana_spent, g.mana_colored) = (0, false); // what this cast's payments spend
    // Twincast and Flare of Duplication copy a spell on the stack: cast as a response is, at the one they pick. With
    // nothing there to copy the cast is refused and costs nothing
    let r = if zone == "hand" && cards::plain_copy(g, c) {
        cards::copy_in_response(g, p, c)
    } else {
        let prev = std::mem::replace(&mut g.player_mut(p).pool.spending, Some(Spending::Card(c)));
        let r = cast_inner(g, p, c, zone);
        g.player_mut(p).pool.spending = prev;
        r
    };
    if g.player(p).spells_this_turn == casts {
        (g.mana_spent, g.mana_colored) = previous;
    }
    r
}

/// p (a person) casts a copy of card c that an effect offers (Isochron Scepter, Mizzix's Mastery: CR 707.12): a cast
/// like any other with no mana cost, so the modes and targets are asked, the additional costs are paid and X is 0. No
/// card moves; cancelling a choice casts nothing
pub fn cast_copy(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    g.mana_spent = 0;
    g.mana_colored = false;
    let prev = std::mem::replace(&mut g.player_mut(p).pool.spending, Some(Spending::Card(c)));
    let r = cast_inner(g, p, c, "copy");
    g.player_mut(p).pool.spending = prev;
    if let Some(why) = r? {
        super::walkers::tell_info(g, p, &why);
        crate::glog!(g, "    the copy of {} is not cast", g.db.get(c).name);
    }
    Ok(())
}

macro_rules! pick {
    ($e:expr) => {
        match $e {
            Some(k) => k,
            None => return Ok(None),
        }
    };
}

/// cast c (already checked legal): target and extra costs, pay from the pool, then the engine casts and resolves it.
/// Choices not yet made by the player (X for now) are made automatically and reported
fn cast_inner(g: &mut Game, p: PlayerId, c: CardId, zone: &str) -> Res<Option<String>> {
    let d = g.db.get(c).clone();
    let cname = d.name.to_string();
    let me = name_of(g, p);
    // the game before anything is paid: where the engine refuses the cast after all, it goes back to this
    let start = g.clone();
    let mut zone = zone.to_string();
    let cit = zone == "citadel"; // Bolas's Citadel: life equal to mana value, no mana cost
    if cit {
        zone = "lib".into();
    }
    // Dauthi Voidwalker's permission: cast from exile without paying its mana cost (the card leaves exile as it is cast)
    let exiled = zone == "ex";
    // a copy of a card (`cast_copy`): no mana cost either, and no card to move
    let copy = zone == "copy";
    let free = exiled || copy;
    if exiled {
        zone = "lib".into();
    }
    // a warped card cast from your exile on a later turn: its mana cost (it leaves exile as it is cast)
    let warp = zone == "warp";
    if warp {
        zone = "lib".into();
    }
    let mut ctx = Ctx::default();
    // the price of this cast with `more` generic mana and `syms` of additional cost in its one total (CR 601.2f): the {X}
    // or kicker a target asks, the {X} the person chooses, kickers. Nothing is ever added to a price already worked out
    let from_gy = zone == "gy";
    // what the price is changed by after it is worked out: the {2} off for each white card exiled (March), and the
    // cards a delve spell does not exile. With the alternative cost paid only the additional costs are left
    let (less, plus, alt_paid) = (std::cell::Cell::new(0u32), std::cell::Cell::new(0u32), std::cell::Cell::new(false));
    let price = |g: &Game, more: u32, syms: &str| -> (u32, String) {
        if alt_paid.get() {
            return (more, syms.to_string());
        }
        let (gn, pips) = if cit || free {
            // no mana cost, but the cost increases are still paid (CR 118.9d)
            engine::mana::cost_of_alt(g, p, c, more, syms).parts()
        } else {
            match from_gy.then(|| legal::gy_mode_with(g, p, c, more, syms)).flatten() {
                Some((_, gn, pips)) => (gn, pips),
                None => legal::base_cost_with(g, p, c, more, syms),
            }
        };
        (gn.saturating_sub(less.get()) + plus.get(), pips)
    };
    let (mut gn, mut pips) = if cit || free { price(g, 0, "") } else { legal::base_cost(g, p, c) };
    let mut add: (u32, String) = (0, String::new()); // the additional cost chosen so far (paid with an alternative cost too)
    let mut gymode = None;
    let mut gyway: Option<engine::gycast::GyWay> = None; // --- gycast: the permission this graveyard cast uses
    if zone == "gy" {
        let Some((kind, gy_generic, gy_pips)) = legal::gy_mode(g, p, c) else {
            return Ok(Some(format!("You can't cast {cname} from your graveyard right now.")));
        };
        (gn, pips) = (gy_generic, gy_pips);
        match kind {
            legal::GyKind::Yawg => {
                if let Some(src) = legal::rivaz_source(g, p, c) {
                    let available = crate::impls::t45_urdragon::rivaz_permissions(g, p, c);
                    let src = if available.len() > 1 {
                        let labels: Vec<String> = available
                            .iter()
                            .enumerate()
                            .map(|(i, _)| format!("Rivaz of the Claw ({} of {})", i + 1, available.len()))
                            .collect();
                        let k = pick!(choices::choose(
                            g,
                            p,
                            "choose",
                            "Cast using which Rivaz of the Claw?",
                            &labels,
                            Some("cancel"),
                            None
                        )?);
                        available[k]
                    } else {
                        src
                    };
                    ctx.rivaz_permission = Some(src);
                    zone = "mgy".into();
                }
            }
            legal::GyKind::Way => {
                // --- gycast: Lurrus, Noctis, Rona: which permission, when several apply (they differ in what they add)
                let mut ws = engine::gycast::ways(g, p, c);
                if engine::gycast::emet_now(g, p, c) {
                    ws.retain(|w| matches!(w.way, engine::gycast::Way::Emet(_))); // Emet-Selch's trigger is resolving
                }
                let k = if ws.len() > 1 {
                    let labels: Vec<String> = ws.iter().map(|w| engine::gycast::label(g, w)).collect();
                    pick!(choices::choose(
                        g,
                        p,
                        "choose",
                        &format!("Cast {cname} from your graveyard how?"),
                        &labels,
                        Some("cancel"),
                        None
                    )?)
                } else {
                    0
                };
                gyway = ws.get(k).cloned();
                zone = "mgy".into();
            }
            legal::GyKind::Escape => zone = "escape".into(), // Underworld Breach: back to the graveyard afterwards
            legal::GyKind::Retrace => zone = "mgy".into(),   // --- urdragon: back to the graveyard as it resolves
            legal::GyKind::Muldrotha => {
                // which of its types this uses up (an artifact creature ...)
                let ts = crate::impls::mine::muld_types(g, p, c);
                let names = |t: &str| match t {
                    "L" => "land",
                    "C" => "creature",
                    "A" => "artifact",
                    "E" => "enchantment",
                    "P" => "planeswalker",
                    _ => "battle",
                };
                let k = if ts.len() > 1 {
                    let labels: Vec<String> = ts.iter().map(|t| names(t).to_string()).collect();
                    let prompt = format!("{cname}: cast it with Muldrotha as which type?");
                    pick!(choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)?)
                } else {
                    0
                };
                ctx.muld_type = Some(ts[k]);
                zone = "mgy".into();
            }
            _ => {}
        }
        gymode = Some(kind);
    }
    // may an alternative cost be paid this way? Not beside another one: escape, flashback, warp, Citadel, a free cast
    let alt_ok = !cit && !free && (zone == "hand" || matches!(gymode, Some(legal::GyKind::Yawg | legal::GyKind::Way)));
    // a card with questions of its own (modes, X, division, alternative cost ...): asked in every zone it is cast from
    let mut asked: Option<crate::impls::vivi_cards::Pay> = None;
    if crate::impls::vivi_cards::asks(g, c) {
        let way = crate::impls::vivi_cards::Way {
            zone: intern(&zone),
            gn,
            pips: pips.clone(),
            alt_ok,
            free: free || cit,
            gyway: gyway.clone(),
        };
        match crate::impls::vivi_cards::ask(g, p, c, &way, &mut ctx)? {
            crate::impls::vivi_cards::Asked::Backed => return Ok(None),
            crate::impls::vivi_cards::Asked::Refused(why) => return Ok(Some(why)),
            crate::impls::vivi_cards::Asked::Go(pay) => {
                (gn, pips) = (pay.gn, pay.pips.clone());
                asked = Some(pay);
            }
        }
    }
    let damn = cname == "Damn";
    if (d.tags.str(Tag::Wipe).is_some() && d.tags.has(Tag::Rem) || damn) && !cit && !free {
        // overload (Cyclonic Rift, Vandalblast, Damn)
        let whole =
            if damn { engine::mana::named_cost(g, p, c, 2, "WW") } else { crate::ai::decks::wipe_cost(g, p, c) };
        let (og, op) = whole.parts();
        let over = format!("overloaded ({}): every one you don't control", mana::cost_text(og, &op));
        let k = if legal::spell_targets(g, p, c).is_some_and(|t| !t.is_empty()) {
            let one = format!("one target ({})", mana::cost_text(gn, &pips));
            pick!(choices::choose(
                g,
                p,
                "choose",
                &format!("{cname}: cast it how?"),
                &[one, over.clone()],
                Some("cancel"),
                None
            )?)
        } else {
            // nothing to target: only the overloaded mode is legal
            let prompt = format!("{cname}: nothing to target, so it can only be cast overloaded");
            pick!(choices::choose(g, p, "choose", &prompt, &[over.clone()], Some("cancel"), None)?);
            1
        };
        if k == 1 {
            if let Some(why) = mana::pay_card_from_pool(g, p, c, og, &op) {
                return Ok(Some(format!("Can't overload {cname}. {why}")));
            }
            crate::glog!(g, "  {me} casts {cname} overloaded");
            engine::cast::cast_card(g, p, c, intern(&zone), Ctx { overload: damn, ..Ctx::default() })?;
            return Ok(None);
        }
    }
    if d.tags.has(Tag::Mastery) && !cit && !exiled {
        // Mizzix's Mastery: one target, or overloaded
        let one = format!("one target ({})", mana::cost_text(gn, &pips));
        let over = "overloaded ({5}{R}{R}{R}): every instant and sorcery card in your graveyard".to_string();
        // (a copy already costs nothing: it cannot be cast for another cost, CR 118.9)
        let k = if copy {
            0
        } else {
            pick!(choices::choose(
                g,
                p,
                "choose",
                &format!("{cname}: cast it how?"),
                &[one, over],
                Some("cancel"),
                None
            )?)
        };
        if k == 1 {
            (gn, pips) = engine::mana::named_cost(g, p, c, 5, "RRR").parts(); // the overload cost, with every increase
            ctx.overload = true;
        } else {
            let Some(pick) = cards::mastery_target(g, p, c)? else { return Ok(None) };
            ctx.mastery_pick = Some(pick);
        }
    }
    // split cards (CR 709): which half, or both fused, and its targets; the cost is that of what is cast
    let split = !crate::impls::split::ways(g, c).is_empty();
    if split {
        let no_cost = cit || free; // no mana cost: only the cost increases already in the price
        let pays = |g: &Game, half: &Cost| no_cost || mana::card_cost_problem(g, p, c, half.generic(), half.pips()).is_none();
        let open = crate::impls::split::open(g, p, c, &pays);
        if open.is_empty() {
            return Ok(Some(format!("{cname}: no half of it has both a target and its mana.")));
        }
        let Some(half) = crate::impls::split::choose(g, p, c, &open, &mut ctx)? else { return Ok(None) };
        if !no_cost {
            (gn, pips) = half.parts();
        }
    }
    match cards::cast_target(g, p, c)? {
        cards::CastTarget::NotNeeded => {}
        cards::CastTarget::Cancelled => return Ok(None),
        cards::CastTarget::Picked(t) => ctx.target = Some(t), // a tagless spell with a creature target
    }
    if let Some(spec) = crate::impls::common::cast_target_spec(g, c) {
        // an Aura whose host is a target (Power Artifact): chosen before the spell is paid for; backing out leaves the
        // card and the mana as they were
        if crate::impls::common::cast_hosts(g, p, c, spec).is_empty() {
            return Ok(Some(format!("{cname} has no {} to enchant right now.", spec.host.noun())));
        }
        ctx.target = Some(pick!(choices::aura_cast_target(g, p, c, spec, true)?));
    }
    // card code's spells with several targets or modes: chosen before anything is paid (those whose number depends on
    // X or the kicks: after it, `cast::announce`)
    let slotted = crate::impls::slotted::has(g, c) && cname != super::confluence::NAME;
    if slotted {
        if let Some(why) = crate::impls::slotted::cant_cast(g, p, c).filter(|_| !split) {
            return Ok(Some(why));
        }
        if !crate::impls::slotted::ask_modes(g, p, c, &mut ctx, true)? {
            return Ok(None);
        }
        // (the others are asked by `specs` below, or with X)
        let asked = specs::spec(&d.name).is_some() || d.tags.str(Tag::Wipe) == Some("rebuke");
        if !asked
            && !crate::impls::slotted::needs_x(g, c)
            && !crate::impls::slotted::ask_targets(g, p, c, &mut ctx, true)?
        {
            return Ok(None);
        }
    }
    // a modal spell of the ability language: its modes, then their targets, are asked as it is cast (`cast::announce`)
    let modes = crate::dsl::open_modes(g, p, c);
    let slot = crate::dsl::spell_slot(g, c, None).filter(|_| !d.tags.has(Tag::Rem));
    if let Some(open) = &modes {
        if open.is_empty() {
            return Ok(Some(format!("{cname} has no legal target right now.")));
        }
    } else if let Some(slot) = &slot {
        // targets are chosen before the spell is paid for (one already named, or asked below, is not asked twice)
        if specs::spec(&d.name).is_none() && ctx.target.is_none() && ctx.face.is_none() {
            if !slot.upto && crate::dsl::slot_targets(g, p, slot, None, Some(c)).is_empty() {
                return Ok(Some(format!("{cname} has no legal target right now.")));
            }
            let t = pick!(choices::slot_target(g, p, slot, None, Some(c), &cname, Some("cancel"))?);
            (ctx.target, ctx.face) = t;
            ctx.announced = true;
        }
    }
    // cast without paying its mana cost (Citadel, a free cast, Molecule Man's miracle {0}), or with no price that X
    // changes: X is 0 (CR 107.3b)
    let x_locked = cit
        || free
        || crate::impls::partials::miracle_free(g, p, c)
        || (gyway.is_none() && d.xcount > 0 && engine::mana::x_free(g, p, c));
    // (card code's spells, modes and the ability language's targets were asked above)
    let own = slotted || modes.is_some() || slot.is_some();
    let aim = if asked.is_none() && !own && !split { choices::cast_aim(g, p, c, &mut ctx)? } else { None };
    if let Some(mut tgts) = aim {
        if x_locked {
            tgts.retain(|x| !matches!(x, Target::Perm(m) if !engine::removal::x_allows(g, c, 0, *m)));
        }
        // targets are chosen before the spell is paid for
        if tgts.is_empty() {
            return Ok(Some(format!("{cname} has no legal target right now.")));
        }
        let kind = d.tags.str(Tag::Tgt).unwrap_or("c");
        let what = format!("{}{}", legal::what(kind), if d.tags.has(Tag::Face) { " or player" } else { "" });
        let labels: Vec<String> = tgts.iter().map(|&x| legal::describe_target(g, p, x)).collect();
        let prompt = format!("{cname}: choose a target ({what})");
        let k = pick!(choices::choose(g, p, "target", &prompt, &labels, Some("cancel"), None)?);
        let x = tgts[k];
        add = legal::target_extra_cost(g, p, c, x);
        if add != (0, String::new()) {
            (gn, pips) = price(g, add.0, &add.1);
        }
        if legal::payment_ways(g, p, c, gn, &pips, 0).is_empty()
            && let Some(why) = mana::card_cost_problem(g, p, c, gn, &pips)
            && !(alt_ok && legal::spell_alt_label(g, p, c).is_some())
        {
            return Ok(Some(format!("Can't cast {cname} on that target. {why}")));
        }
        match x {
            Target::Player(q) => ctx.face = Some(q),
            Target::Perm(m) => ctx.target = Some(m),
        }
        if let Target::Perm(m) = x
            && engine::removal::x_extra(g, p, c, m).is_some()
        {
            ctx.x = g.perm(m).cd.map_or(0, |x| g.db.get(x).cmc as i32);
        }
    }
    // a card with its own resolve code and no Rem tag: what the person must choose (target, mode, cost ...)
    if crate::impls::partials::is_delve_card(&cname) {
        // delve: the price has the whole graveyard taken off; the person says how many cards they exile
        let priced = if cit || free { 0 } else { crate::impls::partials::delve_count(g, p, c) as u32 };
        // (escape's three cards cannot also pay delve)
        let max = priced.saturating_sub(if gymode == Some(legal::GyKind::Escape) { 3 } else { 0 });
        let counts: Vec<u32> =
            (0..=max).rev().filter(|&n| mana::pool_can_pay(g, p, gn + priced - n, &pips)).collect();
        if counts.is_empty() {
            return Ok(Some("Your pool and graveyard cannot pay for delve.".into()));
        }
        let labels: Vec<String> = counts.iter().map(|n| format!("exile {n} cards for delve")).collect();
        let k = if counts.len() > 1 {
            pick!(choices::choose(
                g,
                p,
                "choose",
                &format!("{cname}: how many cards for delve?"),
                &labels,
                Some("cancel"),
                None
            )?)
        } else {
            0
        };
        let n = counts[k];
        plus.set(priced - n); // what is not exiled is paid with mana
        (gn, pips) = price(g, add.0, &add.1);
        ctx.delved = Some(n);
    }
    let pre = if asked.is_some() { specs::Pre::Ok(Default::default()) } else { specs::choose_pre(g, p, c, &mut ctx)? };
    let spec_costs = match pre {
        specs::Pre::Cancel => return Ok(None),
        specs::Pre::Problem(why) => return Ok(Some(why)),
        specs::Pre::Ok(costs) => costs,
    };
    let mut flash_sac = false;
    if d.tags.str(Tag::Rean).is_some() {
        // reanimation: its target is chosen as it's cast
        let (cd, src) = pick!(choices::choose_rean(g, p, c)?);
        ctx.rean_target = Some(cd);
        ctx.rean_src = Some(src);
        ctx.rean_value = f64::from(g.db.get(cd).cmc.max(4)); // how hard opponents try to stop it
        if cname == "Necromancy" && zone == "hand" && legal::sorcery_timing(g, p).is_some() {
            flash_sac = true; // cast as though it had flash: sacrificed at cleanup
        }
    }
    let mut sac_cost = cname == "Deadly Dispute";
    if d.tags.has(Tag::Deluge) {
        // Toxic Deluge: pay X life, all creatures get -X/-X
        // (only what can be paid: none with a life total that can't change, and with K'rrik out the life left for {B})
        let besides = gyway.as_ref().map_or(0, |w| w.life);
        let top = (0..=(g.player(p).life - 1).min(20).max(0))
            .rev()
            .find(|&x| !legal::payment_ways(g, p, c, gn, &pips, besides + x).is_empty())
            .unwrap_or(0);
        let labels: Vec<String> = (0..=top).map(|x| format!("X = {x}")).collect();
        let prompt = format!("{cname}: choose X (you pay X life; creatures with toughness X or less die)");
        let k = pick!(choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)?);
        ctx.deluge_x = Some(k as i32);
    }
    if d.tags.str(Tag::Wipe) == Some("rebuke") {
        // River's Rebuke: "return all nonland permanents target player controls to their owner's hand": the person
        // names the player (the AI's wipe evaluation does it for a seat without one; without it the wipe hit nobody)
        let ps = crate::engine::values::target_players(g, p, crate::cards::Colors::from_letters("U"));
        let labels: Vec<String> = ps.iter().map(|&q| legal::describe_target(g, p, Target::Player(q))).collect();
        let prompt = format!("{cname}: return all nonland permanents of which player?");
        let k = pick!(choices::choose(g, p, "target", &prompt, &labels, Some("cancel"), None)?);
        ctx.victim = Some(ps[k]);
    }
    let mut fodder = None;
    let mut treasure_fodder = false;
    // "... sacrifice a (creature) or pay {n}" (Lash of the Balrog, Louisoix's Sacrifice): which
    let mut or_pay = 0;
    if let Some((what, n)) = cast::sac_or_pay(g, c) {
        let (cands, treasure) = cast::person_sacrifices(g, p, &what); // the commander too
        let mut labels: Vec<String> = cands.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
        if treasure {
            labels.push("a Treasure token".into());
        }
        labels.push(format!("pay {{{n}}} more"));
        let prompt = format!("{cname}: sacrifice which {what}, or pay {{{n}}}?");
        let k = match cands.len() + usize::from(treasure) {
            0 => 0,
            _ => pick!(choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)?),
        };
        match cands.get(k) {
            Some(&m) => fodder = Some(m),
            None if treasure && k == cands.len() => treasure_fodder = true,
            None => or_pay = n,
        }
        if or_pay > 0 {
            add.0 += or_pay;
            (gn, pips) = price(g, add.0, &add.1);
            if let Some(why) = mana::card_cost_problem(g, p, c, gn, &pips) {
                return Ok(Some(format!("Can't cast {cname}. {why}{}", legal::cost_changers(g, p, c))));
            }
        }
    }
    // "sacrifice X creatures: destroy X target creatures" (Eliminate the Competition): X, the targets, the creatures
    if cname == "Eliminate the Competition" {
        let mut targets = crate::engine::removal::legal_targets(g, p, "destroy", "c", false, Some(c));
        let mine: Vec<PermId> = cast::person_sacrifices(g, p, "creature").0;
        let top = mine.len().min(targets.len());
        let labels: Vec<String> = (0..=top).map(|x| format!("X = {x}")).collect();
        let prompt = format!("{cname}: choose X (sacrifice X creatures to destroy X creatures)");
        let x = pick!(choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)?);
        for i in 0..x {
            let l: Vec<String> = targets.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
            let prompt = format!("{cname}: target creature {} of {x}", i + 1);
            let k = pick!(choices::choose(g, p, "target", &prompt, &l, Some("cancel"), None)?);
            ctx.perms.push(targets.remove(k));
        }
        ctx.x = x as i32;
    }
    // "you may exile any number of white cards from your hand: {2} less for each" (March of Otherworldly Light)
    let mut whites: Vec<CardId> = vec![];
    let may_exile = d.abilities.iter().any(|a| {
        matches!(a, crate::dsl::model::Ability::AdditionalCost { text } if text.contains("exile any number of white cards"))
    });
    if may_exile {
        let held: Vec<CardId> =
            engine::values::hand_proper(g, p).into_iter().filter(|&y| y != c && g.db.get(y).colors.has('W')).collect();
        if !held.is_empty() {
            let labels: Vec<String> = (0..=held.len()).map(|k| format!("exile {k}")).collect();
            let prompt = format!("{cname}: exile how many white cards from your hand ({{2}} less for each)?");
            let k = pick!(choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)?);
            let prompt = format!("{cname}: exile a white card from your hand");
            whites = choices::pick_cards(g, p, &held, k, &prompt, "choose")?;
            less.set(2 * k as u32);
            (gn, pips) = price(g, add.0, &add.1);
        }
    }
    // Corpse Dance's buyback {2}
    if cname == "Corpse Dance" && {
        let (xg, xp) = price(g, add.0 + 2, &add.1);
        mana::card_cost_problem(g, p, c, xg, &xp).is_none()
    } {
        let labels = vec!["no buyback".to_string(), "buyback {2}: it goes back to your hand".to_string()];
        let prompt = format!("{cname}: pay the buyback?");
        if pick!(choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)?) == 1 {
            add.0 += 2;
            (gn, pips) = price(g, add.0, &add.1);
            ctx.mode = Some(intern("buyback"));
        }
    }
    // squad {1}{G} (Galadhrim Brigade) and multikicker {1}{G} (Joraga Warcaller): how many times
    if crate::impls::t3_marwyn::has_squad_or_multikicker(&cname) {
        let at = |g: &Game, k: u32| price(g, add.0 + k, &format!("{}{}", add.1, "G".repeat(k as usize)));
        let mut top = 0;
        while top < 20 && {
            let (xg, xp) = at(g, top + 1);
            mana::card_cost_problem(g, p, c, xg, &xp).is_none()
        } {
            top += 1;
        }
        if top > 0 {
            let labels: Vec<String> = (0..=top).map(|k| format!("{k} times")).collect();
            let prompt = format!("{cname}: pay {{1}}{{G}} how many times?");
            let k = pick!(choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)?) as u32;
            if k > 0 {
                add.0 += k;
                add.1.push_str(&"G".repeat(k as usize));
                (gn, pips) = price(g, add.0, &add.1);
                ctx.kicks = k;
            }
        }
    }
    if d.tags.has(Tag::Needsac) {
        // Diabolic Intent: sacrifice a creature as you cast it
        let cre = cast::person_sacrifices(g, p, "creature").0;
        if cre.is_empty() {
            return Ok(Some(format!("{cname} needs a creature to sacrifice as you cast it, and you control none.")));
        }
        let labels: Vec<String> = cre.iter().map(|&m| legal::describe_target(g, p, Target::Perm(m))).collect();
        let prompt = format!("{cname}: sacrifice which creature?");
        let k = pick!(choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)?);
        fodder = Some(cre[k]);
    }
    if cast::has_compiled_cost(g, c) && !cast::additional_cost(g, p, c, true)? {
        return Ok(Some(format!("You can't pay {cname}'s additional cost.")));
    }
    // an alternative cost instead of the mana cost (Snapback's blue card, Baleful Mastery's {1}{B}, Deadly Rollick free
    // with your commander out): the person's choice when the mana cost can be paid too
    if alt_ok
        && asked.is_none()
        && let Some(label) = legal::spell_alt_label(g, p, c)
    {
        // (with K'rrik out a {B} can be paid with 2 life, so the mana way is open without black mana: Snuff Out)
        let mana_way = !legal::payment_ways(g, p, c, gn, &pips, 0).is_empty();
        let use_alt = if mana_way {
            let labels = vec![format!("pay {}", mana::cost_text(gn, &pips)), label];
            pick!(choices::choose(g, p, "choose", &format!("{cname}: how do you pay?"), &labels, Some("cancel"), None)?)
                == 1
        } else if legal::alt_takes_life(g, p, c) {
            // (life is never paid unasked)
            let prompt = format!(
                "{cname}: your floating mana can't pay its mana cost. Pay life instead, or cancel to make more mana first?"
            );
            pick!(choices::choose(g, p, "choose", &prompt, &[label], Some("cancel"), None)?);
            true
        } else {
            true
        };
        if use_alt {
            if let Some(why) = mana::card_extra_problem(g, p, c, add.0, &add.1) {
                return Ok(Some(format!("Can't cast {cname} on that target. {why}")));
            }
            cast::clear_mana_record(g);
            if !pay_spell_alt(g, p, c)? {
                return Ok(Some(format!("Can't pay {cname}'s alternative cost.")));
            }
            (gn, pips) = add.clone(); // an additional cost is still paid
            alt_paid.set(true);
        }
    }
    // X and the kickers are chosen before anything is paid, and the whole price is paid at once (601.2b, 601.2f)
    let tagged_x = d.tags.has(Tag::Tokx) || d.tags.has(Tag::Xtutor) || d.tags.has(Tag::Xdrain);
    // a spell whose own asks choose X (Stargaze, Comet Storm) or Crackle with Power is not asked again
    let spec_x = specs::spec(&d.name).is_some_and(|a| a.iter().any(|k| matches!(k, specs::Ask::X | specs::Ask::Comet)));
    // (a split card's record counts no {X}: Shatterskull Smashing)
    let smashing = crate::impls::vivi_lands::is_smashing(&d.name);
    // Disembowel and the like: the X their target asks is in the price already, so it is not asked; Kozilek's Command,
    // whose other modes read X too, may still take more
    let aimed_x = ctx.target.filter(|&m| engine::removal::x_extra(g, p, c, m).is_some()).map(|_| ctx.x.max(0) as u32);
    let may_ask_x = aimed_x.is_none() || cname == "Kozilek's Command";
    let x_cap = gyway.as_ref().and_then(|w| w.x_cap).map_or(specs::X_MOST, |k| k.max(0) as u32);
    // the life the other costs take, which what is paid for symbols has to leave
    let flashback_life = d.tags.int(Tag::Fblife).filter(|_| gymode == Some(legal::GyKind::Flashback));
    let besides = gyway.as_ref().map_or(0, |w| w.life)
        + flashback_life.map_or(0, |n| n as i32)
        + ctx.deluge_x.unwrap_or(0)
        // Bitter Triumph with no card to discard: its 3 life is part of the cost, whatever is chosen
        + if cname == "Bitter Triumph" && !engine::values::hand_proper(g, p).iter().any(|&x| x != c) { 3 } else { 0 }
        + if cit { d.cmc as i32 } else { 0 };
    let x_locked = x_locked || alt_paid.get();
    let mut priced = specs::Price { at: &price, add: add.clone(), x_locked, x_cap, life: besides };
    if d.tags.has(Tag::Crackle) && !x_locked {
        // {X}{X}{X}{R}{R}: 5X damage to each of up to X targets
        let top = priced.most(g, p, c, 3, x_cap);
        let labels: Vec<String> = (0..=top).map(|x| format!("X = {x}")).collect();
        let prompt = format!("{cname}: choose X (it costs {{X}}{{X}}{{X}} more; 5X damage to each of up to X targets)");
        let k = pick!(choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)?) as u32;
        priced.add.0 += 3 * k;
        ctx.x = k as i32;
    }
    if !specs::choose_post(g, p, c, &mut ctx, &mut priced)? {
        return Ok(None);
    }
    // every {X} in the cost costs X ({X}{X}: 2X each)
    let per = d.xcount.max(1);
    let mut x_asked = None;
    if asked.is_none()
        && !x_locked
        && may_ask_x
        && (tagged_x || (d.xcount > 0 || smashing) && !d.tags.has(Tag::Crackle) && !spec_x)
    {
        // Before 2026-11-07 only the three tags asked, so Torment of Hailfire, Hangarback Walker and Mockingbird were
        // cast with X = 0 in practice mode
        let top = priced.most(g, p, c, per, x_cap);
        // where X is the number of targets, no more than there are (CR 601.2c)
        let top = crate::impls::slotted::x_cap(g, p, c, &ctx).map_or(top, |n| top.min(n));
        let least = aimed_x.unwrap_or(0);
        let ok = |x: &u32| winnower_x_ok(g, p, c, (least + *x) as i32);
        if !(0..=top).any(|x| ok(&x)) {
            return Ok(Some(format!("Void Winnower: {cname} with an even mana value can't be cast.")));
        }
        let x = if top > 0 {
            // every number up to 24, then round ones and the whole pool (infinite mana)
            let xs: Vec<u32> = choices::amount_choices(top).into_iter().filter(ok).collect();
            let labels: Vec<String> = xs.iter().map(|x| format!("X = {}", least + x)).collect();
            let each = if per > 1 { format!(", {per} mana for each") } else { String::new() };
            let prompt = format!("{cname}: choose X (paid from what is left in your pool{each})");
            xs[pick!(choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)?)]
        } else {
            0
        };
        priced.add.0 += per * x;
        ctx.x = (aimed_x.unwrap_or(0) + x) as i32;
        x_asked = Some(x);
    }
    if priced.add != add {
        add = priced.add;
        (gn, pips) = price(g, add.0, &add.1);
    }
    let mut life = 0;
    // (the symbols of the price as it now stands: none after Snuff Out's 4 life, and only an additional cost's on a free
    // cast)
    let phy = legal::life_symbols(g, p, c, &pips);
    if !phy.is_empty() {
        // {B/P}: its colour, or 2 life (your choice)
        // (a way the other costs' life leaves short is still offered, and refused below with what it all comes to)
        let ways = legal::payment_ways(g, p, c, gn, &pips, 0);
        if ways.is_empty() {
            let why = match alt_paid.get() {
                true => mana::card_extra_problem(g, p, c, gn, &pips),
                false => mana::card_cost_problem(g, p, c, gn, &pips),
            }
            .unwrap_or_default();
            return Ok(Some(format!(
                "Can't cast {cname}. {why} Its Phyrexian mana can be paid with 2 life each instead."
            )));
        }
        // (what the other costs' life already rules out is not asked: it is refused below)
        let k = if engine::mana::can_pay_life(g, p, ways[0].0 + besides) {
            pick!(mana::ask_way(g, p, &cname, &phy, &pips, &ways)?)
        } else {
            0
        };
        life = ways[k].0;
        gn = engine::mana::symbol_generic(g, p, c, gn, &pips, &ways[k].1);
        pips = ways[k].1.clone();
    }
    if let Some(w) = &gyway
        && w.life > 0
        && !engine::mana::can_pay_life(g, p, life + w.life)
    {
        // --- gycast: Noctis's life and the Phyrexian symbols' life are paid together; refused before anything is paid
        return Ok(Some(format!(
            "Can't cast {cname}. Its Phyrexian mana costs {life} life and {} costs {} more: you can't pay {} life.",
            engine::gycast::permission_name(g, p, c),
            w.life,
            life + w.life
        )));
    }
    if life > 0 && !engine::mana::can_pay_life(g, p, life + besides) {
        return Ok(Some(format!(
            "Can't cast {cname}. Its Phyrexian mana costs {life} life and its other costs {besides} more: you can't pay {} \
             life.",
            life + besides
        )));
    }
    // the additional cost (Natural Order's sacrifice, Seize the Spoils' discard) is paid before the mana (601.2h: in any
    // order), so the mana is checked first: the person can still back out with nothing paid
    if d.has_dsl() && !asked.as_ref().is_some_and(|a| a.alt) {
        let problem = match alt_paid.get() {
            true => mana::card_extra_problem(g, p, c, gn, &pips),
            false => mana::card_cost_problem(g, p, c, gn, &pips),
        };
        if let Some(why) = problem {
            return Ok(Some(format!("Can't cast {cname}. {why}{}", legal::cost_changers(g, p, c))));
        }
    }
    // the Citadel card is still on top: asked before anything is paid
    if cit && g.player(p).library.last() != Some(&c) {
        return Ok(Some("The top card of your library has changed.".into()));
    }
    // a lock judges the half that was chosen (Invent, Tear), before anything is paid
    let spell = crate::impls::faces::cast_as(g, c, &ctx);
    if spell != c && engine::cast::forbidden(g, p, c, spell, &zone) {
        return Ok(Some(format!("Something on the battlefield stops you casting {} right now.", card_name(g, spell))));
    }
    // the additional cost (a sacrifice, a discard) is paid once every choice is made, so that backing out of one of
    // them (X) leaves nothing paid; it is paid before the mana (601.2h: in any order)
    if cast::has_compiled_cost(g, c) {
        let spent = cast::take_mana_record(g, p);
        let _life = engine::mana::reserve_life(life + gyway.as_ref().map_or(0, |w| w.life));
        if !cast::additional_cost_ctx(g, p, c, false, &mut ctx)? {
            return Ok(None); // cancelled
        }
        cast::put_mana_record(g, spent);
    }
    // convoke: the chosen creatures are tapped with the payment, and untapped again if it fails
    let tap = asked.as_ref().map(|a| a.tap.clone()).unwrap_or_default();
    crate::impls::vivi_cards::set_tapped(g, &tap, true);
    let problem = if asked.as_ref().is_some_and(|a| a.alt) {
        cast::clear_mana_record(g);
        if !pay_spell_alt(g, p, c)? {
            return Ok(Some(format!("Can't pay {cname}'s alternative cost.")));
        }
        None
    } else if alt_paid.get() {
        // (the alternative cost is paid and recorded: only the additional cost is left)
        mana::pay_card_extra(g, p, c, gn, &pips)
    } else if asked.is_none() && d.tags.has(Tag::Convoke) {
        // convoke: the person picks the creatures, and the pool pays the rest
        g.mana_spent = 0;
        g.mana_colored = false;
        cards::convoke_pay(g, p, c, gn, &pips)?
    } else {
        mana::pay_card_from_pool(g, p, c, gn, &pips)
    };
    if let Some(why) = problem {
        crate::impls::vivi_cards::set_tapped(g, &tap, false);
        return Ok(Some(format!("Can't cast {cname}. {why}{}", legal::cost_changers(g, p, c))));
    }
    if let Some(y) = asked.as_ref().and_then(|a| a.pitch) {
        crate::impls::vivi_spells::exile_from_hand(g, p, y, &cname);
    }
    if life > 0 {
        engine::life::lose_life(g, p, life, Some(p), "other", None)?;
        crate::glog!(g, "  {me} pays {life} life for {cname}'s Phyrexian mana");
    }
    if cit {
        // (it is on the stack: a cost that moved the library leaves it where it was)
        let pl = g.player_mut(p);
        if let Some(i) = pl.library.iter().rposition(|&x| x == c) {
            pl.library.remove(i);
        }
        let mv = engine::cast::stack_mv(g, c, &ctx); // of the part cast (a split card's half)
        engine::life::lose_life(g, p, mv as i32, Some(p), "other", None)?;
        g.player_mut(p).stat(intern("citadel_casts"), 1);
        crate::glog!(g, "  {me} casts {cname} from the top for {mv} life (Citadel)");
    }
    if x_asked.is_some() {
        if &*d.name == "Mockingbird" {
            mockingbird_pick(g, p, gn + pips.chars().count() as u32, &mut ctx)?;
        }
    }
    // every mana payment is made: a cost paid from here on (a discard that casts a madness card) leaves the record alone
    let spent = cast::take_mana_record(g, p);
    specs::pay_costs(g, p, c, &spec_costs)?;
    for x in whites {
        let pl = g.player_mut(p);
        if let Some(i) = pl.hand.iter().position(|&y| y == x) {
            pl.hand.remove(i);
            pl.exile.push(x);
        }
    }
    if treasure_fodder && !cast::pay_fodder(g, p, cast::Fodder::Treasure)? {
        return Ok(Some("The Treasure chosen for the additional cost is gone.".into()));
    }
    if let Some(f) = fodder {
        crate::glog!(g, "  {me} sacrifices {} for {cname}", perm_name(g, f));
        if !cast::pay_fodder(g, p, cast::Fodder::Perm(f))? {
            return Ok(Some("The chosen creature cannot be sacrificed.".into()));
        }
    }
    if gymode == Some(legal::GyKind::Sac3) {
        // Dread Return's flashback: sacrifice three creatures
        for i in 0..3 {
            let cre: Vec<PermId> =
                g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).phased).collect();
            choices::sacrifice_creature(
                g,
                p,
                &cre,
                &format!("{cname} flashback: sacrifice a creature ({} of 3)", i + 1),
            )?;
        }
    }
    if gymode == Some(legal::GyKind::Flashback)
        && let Some(n) = d.tags.int(Tag::Fblife).filter(|_| d.tags.has(Tag::Fblife))
    {
        engine::life::lose_life(g, p, n, Some(p), "other", None)?;
    }
    if gymode == Some(legal::GyKind::Escape) {
        // exile three other cards from your graveyard
        let others: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&y| y != c).collect();
        let prompt = format!("Escape {cname}: exile a card from your graveyard");
        for x in choices::pick_cards(g, p, &others, 3, &prompt, "choose")? {
            let pl = g.player_mut(p);
            if let Some(i) = pl.gy.iter().position(|&y| y == x) {
                pl.gy.remove(i);
            }
            pl.exile.push(x);
        }
    }
    if gymode == Some(legal::GyKind::Retrace) {
        // retrace: discard a land card as an additional cost
        let lands: Vec<CardId> = g.player(p).hand.iter().copied().filter(|&y| g.db.get(y).land).collect();
        let prompt = format!("Retrace {cname}: discard a land card");
        let x = choices::pick_cards(g, p, &lands, 1, &prompt, "choose")?[0];
        zones::discard_cards(g, p, &[x])?;
    }
    if std::mem::take(&mut sac_cost) {
        choices::sac_artifact_or_creature(g, p, &cname)?;
    }
    if let Some(w) = &gyway {
        // --- gycast: the way's extra costs after the mana (Noctis's 3 life, Rona's two cards), and what the spell carries
        if !engine::gycast::pay_extra_person(g, p, c, w)? {
            return Ok(Some(format!("Can't cast {cname}: its extra cost can't be paid.")));
        }
        engine::gycast::commit(w, &mut ctx);
    }
    // whose exile the card is in: the permission's, else the caster's own (Beseech's find), else anyone's
    let holder = |g: &Game| {
        super::gaps_c::exile_permits(g, p, c)
            .or_else(|| g.player(p).exile.contains(&c).then_some(p))
            .or_else(|| g.players.iter().find(|q| q.exile.contains(&c)).map(|q| q.id))
    };
    if exiled && let Some(q) = holder(g) {
        ctx.owner = Some(q); // still theirs: it goes back to their graveyard
        if ctx.rean_target.is_some() {
            g.player_mut(q).exile.take(c);
        } else {
            zone = "exile".into();
        }
    }
    if warp {
        crate::impls::generic_paths::warp_leaves_exile(g, p, c);
    }
    cast::put_mana_record(g, spent);
    // every cost beside the mana is paid above; Big Score's discard alone is left to `cast_card`
    ctx.extra_paid = !d.tags.has(Tag::Discard1);
    if ctx.rean_target.is_some() {
        return cast_rean(g, p, c, &zone, ctx, flash_sac);
    }
    let (kicks, before) = (ctx.kicks, g.player(p).perms.clone());
    let out = cast::cast_outcome(g, p, c, intern(&zone), ctx)?;
    if !out.was_cast() {
        // no legal target, or a target or mode backed out of: nothing is paid (CR 601.2c, 732.1)
        *g = start;
        return Ok(Some(format!("Can't cast {cname} now.")));
    }
    if exiled {
        permission_used(g, p, c); // cast in a main phase: the card exiled again needs a new one
    }
    if out.resolved() && kicks > 0 && crate::impls::t3_marwyn::has_squad_or_multikicker(&cname) {
        crate::impls::t3_marwyn::after_kicks(g, p, c, kicks, &before)?;
    }
    Ok(None)
}

/// a reanimation spell (paid): the same steps the AI's reanimation takes, with the person's target. Auras like
/// Animate Dead are modelled as the effect only, as the AI's are
fn cast_rean(g: &mut Game, p: PlayerId, c: CardId, zone: &str, ctx: Ctx, flash_sac: bool) -> Res<Option<String>> {
    let from_hand = zone == "hand";
    let copy = zone == "copy"; // a copy of a card: no card leaves a zone, and none goes to one
    let pl = g.player_mut(p);
    let src_zone = if from_hand { &mut pl.hand } else { &mut pl.gy };
    if !copy && let Some(i) = src_zone.iter().position(|&x| x == c) {
        src_zone.remove(i);
    }
    pl.spells_this_turn += 1;
    pl.stat(intern("spells_cast"), 1);
    pl.cast_names.insert(c);
    engine::gycast::spend(g, &ctx); // --- gycast: a Lurrus cast of a reanimation spell uses the permission, countered or not
    let (cd, src) = (ctx.rean_target.unwrap(), ctx.rean_src.unwrap());
    let extra = if src != p { format!(" in {}'s graveyard", name_of(g, src)) } else { String::new() };
    crate::glog!(g, "  {} casts {} targeting {}{extra}", name_of(g, p), card_name(g, c), card_name(g, cd));
    // where the card goes once the spell has left the stack: its owner's graveyard (played free from exile, a Lurrus
    // cast), or exile (flashback, a permission that exiles it instead)
    let spell_zone = intern(zone);
    macro_rules! dest_push {
        ($c:expr) => {{
            let owner = ctx.owner.unwrap_or(p);
            if copy {
            } else if spell_zone == "gy" || ctx.gy_exile {
                g.player_mut(owner).exile.push($c)
            } else {
                g.player_mut(owner).gy.push($c)
            }
        }};
    }
    if g.over || !g.player(p).alive {
        return Ok(None);
    }
    let value = ctx.rean_value;
    // (its target may have been changed, and its controller: the creature returns for whoever controls it)
    let Some((who, now)) = stack::cast_window(g, p, c, spell_zone, ctx.clone(), value, vec![])? else {
        return Ok(None);
    };
    if !g.hooks.is_empty() && crate::cardcode::gy_response(g, who, value, now.rean_src.unwrap_or(src))? {
        dest_push!(c);
        return Ok(None);
    }
    let cd = now.rean_target.unwrap_or(cd);
    let n0 = g.player(who).perms.len();
    crate::ai::seph_rean_resolve(g, who, c, &now)?;
    if flash_sac {
        // Necromancy at instant speed: its enter effects, then gone
        let new: Vec<PermId> =
            g.player(who).perms.iter().skip(n0).copied().filter(|&m| g.perm(m).cd == Some(cd)).collect();
        for m in new {
            crate::glog!(g, "    {} is sacrificed (Necromancy was cast at instant speed)", perm_name(g, m));
            zones::die(g, m, "sac")?;
        }
    }
    dest_push!(c);
    engine::life::check_state(g)?;
    Ok(None)
}

// ------------------------------------------------------------------ simultaneous triggers
fn trig_label(g: &Game, t: &crate::hooks::Trigger) -> String {
    if let crate::hooks::TrigAct::Madness { c, .. }
    | crate::hooks::TrigAct::GyShuffle { c, .. }
    | crate::hooks::TrigAct::CastCounter { c, .. } = &t.act
    {
        // these triggers have no source permanent: the card is the source
        return format!("{}: {}", g.db.get(*c).name, t.name.unwrap_or("None"));
    }
    let n = match t.src {
        Some(m) => g.perm(m).cd.map(|c| g.db.get(c).name.to_string()).unwrap_or_else(|| g.perm(m).name.to_string()),
        None => String::new(),
    };
    format!("{n}: {}", t.name.unwrap_or("None"))
}

/// the person orders their own simultaneous triggers (which resolves first); the AI keeps the code's order
/// (Python's `_order_triggers`)
pub fn order_triggers(g: &mut Game, mut real: Vec<crate::hooks::Trigger>) -> Res<Vec<crate::hooks::Trigger>> {
    crate::impls::kr_weaponry::karn_first(g, &mut real, true); // the AI: Karn's mana before Thran Weaponry's echo
    if real.len() < 2 || !g.humans.any() {
        return Ok(real);
    }
    let mut out = vec![];
    let mut i = 0;
    while i < real.len() {
        let mut j = i;
        while j < real.len() && real[j].controller == real[i].controller {
            j += 1;
        }
        let mut group: Vec<crate::hooks::Trigger> = real[i..j].to_vec();
        let q = group[0].controller;
        if super::is_human(g, q) && group.len() > 1 {
            let mut left = group.clone();
            let mut first = vec![];
            let key = g.player(q).key;
            let last: Option<Vec<String>> = g.trig_orders.iter().find(|x| x.0 == key).map(|x| x.1.clone());
            let mut same = last.as_ref().is_some_and(|l| {
                let mut a = l.clone();
                let mut b: Vec<String> = left.iter().map(|t| trig_label(g, t)).collect();
                a.sort();
                b.sort();
                a == b
            });
            while left.len() > 1 {
                if super::combos::niv_pings_standing(g, &left) {
                    break; // every Niv-Mizzet ping goes to the standing target: their order can't matter
                }
                let labels: Vec<String> = left.iter().map(|t| trig_label(g, t)).collect();
                if labels.iter().all(|l| *l == labels[0]) {
                    break; // the rest are the same trigger (four Sephiroth drains): their order can't matter
                }
                let extra: Vec<String> = match (&last, same) {
                    (Some(l), true) => vec![format!("Same order as last time ({})", l.join(", then "))],
                    _ => vec![],
                };
                let mut shown = extra.clone();
                shown.extend(labels);
                let k = choices::choose_one(g, q, "choose", "Your triggers: which resolves first?", &shown)?;
                if same && k == 0 {
                    for name in last.as_ref().unwrap() {
                        let pos = left.iter().position(|t| &trig_label(g, t) == name).unwrap();
                        first.push(left.remove(pos));
                    }
                    break;
                }
                first.push(left.remove(k - extra.len()));
                same = false;
            }
            first.extend(left);
            let labels: Vec<String> = first.iter().map(|t| trig_label(g, t)).collect();
            match g.trig_orders.iter_mut().find(|x| x.0 == key) {
                Some(e) => e.1 = labels,
                None => g.trig_orders.push((key, labels)),
            }
            first.reverse(); // pushed in reverse: the first to resolve goes on top
            group = first;
        }
        out.extend(group);
        i = j;
    }
    Ok(out)
}

/// the commander a `{"do": "cast", "zone": "cmd"}` action means: the one named by `"cmd"` (its index among the
/// seat's commanders, or its name), else the first one in the command zone
fn commander_of(g: &Game, p: PlayerId, act: &Value) -> Option<CardId> {
    let pl = g.player(p);
    let named = match act.get("cmd") {
        Some(Value::Number(n)) => n.as_u64().and_then(|i| pl.commanders().nth(i as usize)),
        Some(Value::String(s)) => pl.commanders().find(|&c| g.db.get(c).name.eq_ignore_ascii_case(s)),
        _ => None,
    };
    named.or_else(|| pl.cmds_in_zone().next()).or(Some(pl.cmd))
}
