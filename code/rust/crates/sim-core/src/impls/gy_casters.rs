//! The cards that cast from a graveyard (--- gycast, P2a). The model, the prices and the casts are `engine::gycast`; this file
//! is each card's hooks.
//!
//! - **Emet-Selch of the Third Seat**: "Spells you cast from your graveyard cost {2} less to cast." A `cost` hook: every
//!   cast from the graveyard the engine prices (`cost_of_x`, `cost_of_alt`: flashback, escape, Yawgmoth's Will, Lurrus ...)
//!   sees it, once for each Emet-Selch its controller has, on top of the other reductions and taxes (CR 601.2f: the reduction
//!   takes generic mana only, never below {0}). Its trigger (P2b) is below.
//! - **Lurrus of the Dream-Den** and **Noctis, Prince of Lucis**: the permission is `gycast::ways`; here the AI's option, one
//!   for each source (the card it likes best), cast through `gycast::ai_cast`. A person casts from the graveyard menu
//!   (`human::legal`, `GyKind::Way`), so the hook offers a person nothing.
//! - **Rona, Sheoldred's Faithful**: the discard way is on Rona's own graveyard hook (the AI); the cast trigger is compiled.
//! - **Emet-Selch's trigger** (P2b): "Whenever one or more opponents lose life, you may cast target instant or sorcery card
//!   from your graveyard. If that spell would be put into your graveyard, exile it instead. Do this only once each turn."
//!   The hook runs at once on each opponent's loss; losses of one event (`life::loss_event_key`) queue it once, and only while
//!   this Emet-Selch's permission is unused and a spell card is there. The target is chosen as it resolves (the engine's
//!   at-once hooks have no stack-time target choice: GYC-L6); it resolves even if the Emet-Selch left. The cast ignores type
//!   timing (`gycast::emet_now`); the price is the spell's mana cost less Emet-Selch's {2}; a decline keeps the permission.
//! - **Vohar, Vodalian Desecrator**: {T}: loot, and a discarded instant or sorcery drains 1; {2}, sacrifice, as a sorcery: the
//!   card named (chosen before the cost is paid, checked again as it resolves) may be cast this turn (`Player::gy_grant`).
//! - **Bösium Strip**: {3}, {T}: the top card of the graveyard, while it is an instant or sorcery, may be cast this turn
//!   (`Player::strip_turn`, read by `gycast::ways`: the next card is the new top once one is cast).
//! - **Dralnu, Lich Lord**: {T}: an instant or sorcery card in the graveyard gains flashback this turn (`Player::fb_grant`,
//!   Snapcaster Mage's mark). His damage-to-sacrifice replacement is not modelled (Partial).
//!
//! AI (PROVISIONAL, `engine::gycast` constants): an option is the card's `card_utility` less the way's price; a way that
//! pays life only above `PHYREXIAN_LIFE_FLOOR`.

use crate::ai::brain::{Situation, card_utility};
use crate::cards::CardDb;
use crate::engine::choice::{Slot, Spec, Tgt, TrigChoice};
use crate::engine::cost::Cost;
use crate::engine::gycast::{self, GyWay, Way};
use crate::engine::life::{gain, lose_life};
use crate::engine::mana::{can_pay, cost_of, pay};
use crate::engine::stack::{ability_run_w, queue_triggers, target_window};
use crate::engine::zones::{die, draw};
use crate::flow::Res;
use crate::hooks::{Action, Call, Event, Opt, Registry, Src, TrigAct, Trigger};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::partials::at_once;
use crate::state::{DataKey, Game, Val};

pub const EMET: &str = "Emet-Selch of the Third Seat";
pub const STRIP: &str = "Bösium Strip";
const VOHAR: &str = "Vohar, Vodalian Desecrator";
const DRALNU: &str = "Dralnu, Lich Lord";
pub const LURRUS: &str = "Lurrus of the Dream-Den";
pub const NOCTIS: &str = "Noctis, Prince of Lucis";
pub const RONA: &str = "Rona, Sheoldred's Faithful";

// ------------------------------------------------------------------ Emet-Selch
/// the generic mana off a spell its controller casts from a graveyard
fn emet_cost(g: &Game, src: Src, caster: PlayerId, c: CardId) -> i32 {
    if g.perm(src).owner == caster && gycast::from_gy(g, caster, c) { -2 } else { 0 }
}

/// this Emet-Selch is on the battlefield with its abilities on
fn emet_live(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased && !x.neutered
}

/// "Whenever one or more opponents lose life, you may cast target instant or sorcery card from your graveyard ...": an
/// opponent's loss queues the trigger once for the opponents who lose life together (`life::loss_event_key`), while the
/// permission is unused and a card is there; it comes back here as the sentinel `Life { p: you, n: 0 }` to resolve
fn emet_lose(g: &mut Game, src: Src, q: PlayerId, n: i32) -> Res {
    // the sentinel of a trigger already on the stack resolves for the player it was put there for (CR 603.3a), even if the
    // Emet-Selch has changed controller since
    if n == 0 && matches!(g.trig_ctl, Some((s, c)) if s == src && c == q) {
        return emet_resolve(g, src, q);
    }
    let o = g.perm(src).owner;
    if q == o
        || n <= 0
        || !emet_live(g, src)
        || !g.opps(o).any(|x| x == q)
        || gycast::used_this_turn(g, src)
        || gycast::spell_cards(g, o).is_empty()
    {
        return Ok(());
    }
    let (w, s) = crate::engine::life::loss_event_key(g);
    if let Some(Val::List(v)) = g.perm(src).data.get(DataKey::EmetBatch)
        && v.as_slice() == [Val::Int(w), Val::Int(s)]
    {
        return Ok(()); // another opponent losing life in the same event
    }
    queue_triggers(
        g,
        vec![Trigger::new(
            o,
            Some(src),
            TrigAct::Hook { event: Event::LoseLife, call: Call::Life { p: o, n: 0, first: false } },
        )],
    )?;
    // (the key as the queueing left it, as Ob Nixilis records it: a flush moves the counters, so the next event differs)
    let (w, s) = crate::engine::life::loss_event_key(g);
    g.perm_mut(src).data.set(DataKey::EmetBatch, Val::List(vec![Val::Int(w), Val::Int(s)]));
    Ok(())
}

/// the trigger resolves (even if the Emet-Selch has left): the player may cast one instant or sorcery card from the
/// graveyard, ignoring type timing, exiled afterwards. The AI casts the card whose play is worth most when that is more than
/// `EMET_CAST_MIN`; a person chooses the card, or none (the permission stays unused when nothing is cast)
fn emet_resolve(g: &mut Game, src: Src, o: PlayerId) -> Res {
    let cands = |g: &Game| gycast::spell_cards(g, o);
    if !g.player(o).alive || cands(g).is_empty() || gycast::used_this_turn(g, src) {
        return Ok(());
    }
    // the card is the trigger's target, named as it goes on the stack; whether to cast it is decided as it resolves
    let Some(c) = emet_target(g, src, o)? else { return Ok(()) };
    if gycast::used_this_turn(g, src) {
        return Ok(());
    }
    if !crate::impls::line_check::instant_speed_ok(g, o) {
        return Ok(()); // cast while the trigger resolves: not past an opponent's Teferi, Time Raveler
    }
    if crate::human::is_human(g, o) {
        return emet_person(g, src, o, vec![c]);
    }
    if emet_counter(g, o, src, c)? {
        return Ok(()); // --- gycast P2c: a counterspell from the graveyard at the spell this life loss came from
    }
    if let Some((_, _, a)) = emet_best(g, o, src, &[c])? {
        crate::glog!(g, "    {} casts {} from the graveyard (Emet-Selch)", g.player(o).name, g.db.get(c).name);
        gycast::with_now(g, o, c, Some(src), |g| crate::ai::act::perform(g, o, &a))?;
    }
    Ok(())
}

/// the trigger's target, an instant or sorcery card of o's graveyard: the person's choice, or the AI's (the counterspell
/// it would cast now, else the card worth most to cast, else any)
fn emet_target(g: &mut Game, src: Src, o: PlayerId) -> Res<Option<CardId>> {
    let cands =
        move |g: &Game| -> Vec<Tgt> { gycast::spell_cards(g, o).into_iter().map(|c| Tgt::Card(c, o)).collect() };
    let legal =
        move |g: &Game, t: Tgt| matches!(t, Tgt::Card(c, q) if q == o && gycast::spell_cards(g, o).contains(&c));
    let label = "Emet-Selch of the Third Seat triggers: choose a target instant or sorcery card in your graveyard";
    let slot = Slot::one(label, &cands, &legal);
    let ai = move |g: &Game| -> Option<TrigChoice> {
        let mut h = g.clone(); // (weighing the cards prices and tries them)
        let cs = gycast::spell_cards(&h, o);
        let counter = emet_counter_card(&mut h, o, src, &cs).map(|x| x.0);
        let c = match counter {
            Some(c) => c,
            None => match emet_best(&mut h, o, src, &cs) {
                Ok(Some(b)) => b.1,
                _ => *cs.first()?,
            },
        };
        Some(TrigChoice { targets: vec![(0, Tgt::Card(c, o))], had_targets: true, ..Default::default() })
    };
    let name = "may cast target instant or sorcery card from your graveyard";
    let ch = target_window(g, o, Some(src), name, None, &Spec::single(&slot), &ai)?;
    Ok(ch.and_then(|ch| ch.card(0)))
}

/// the card of `cs` the AI would cast now under the trigger, with its worth and how
fn emet_best(g: &mut Game, o: PlayerId, src: Src, cs: &[CardId]) -> Res<Option<(f64, CardId, Action)>> {
    let mut best: Option<(f64, CardId, Action)> = None;
    for &c in cs {
        if best.as_ref().is_some_and(|b| b.1 == c) {
            continue;
        }
        let Some(Opt { utility, act: Some(a), .. }) = crate::ai::brain::gy_best(g, o, c, Some(src))? else { continue };
        if utility > gycast::EMET_CAST_MIN && best.as_ref().is_none_or(|b| utility > b.0) {
            best = Some((utility, c, a));
        }
    }
    Ok(best)
}

/// a person's cast under the trigger: the card (or none), X when it has one, the mana from their sources, then the cast
/// through the graveyard menu's path with the permission set (`gycast::emet_now`)
fn emet_person(g: &mut Game, src: Src, o: PlayerId, cands: Vec<CardId>) -> Res {
    use crate::human::{choices, mana};
    let ok: Vec<CardId> = cands
        .into_iter()
        .filter(|&c| {
            // (a counterspell is checked against the spells on the stack by `check_cast_gy_by`: --- gycast P2c)
            gycast::with_now(g, o, c, Some(src), |g| crate::human::legal::check_cast_gy_tapping(g, o, c).is_none())
        })
        .collect();
    if ok.is_empty() {
        crate::glog!(g, "    {} has no instant or sorcery card in the graveyard it can cast now", g.player(o).name);
        return Ok(());
    }
    let labels: Vec<String> = ok.iter().map(|&c| choices::card_label(g, c)).collect();
    let prompt =
        "Emet-Selch of the Third Seat: cast an instant or sorcery card from your graveyard (exiled afterwards)?";
    let Some(k) = choices::choose(g, o, "choose", prompt, &labels, Some("decline"), None)? else { return Ok(()) };
    let c = ok[k];
    if g.db.get(c).tag(crate::tag::Tag::Ctr) {
        return emet_person_counter(g, src, o, c);
    }
    gycast::with_now(g, o, c, Some(src), |g| {
        // X: the most the sources can pay for, asked before the mana is tapped (the cast then asks again of what is in the pool)
        let per = g.db.get(c).xcount as i32;
        // the person's price, every printed symbol in it, and what of it their sources are tapped for (the rest is life)
        let quote = |g: &Game, x: i32| {
            let (gn, mut pips) = crate::human::legal::quoted(g, o, c, |g| gycast::price(g, o, c, x).parts());
            crate::human::legal::unwritten_symbols(g, o, c, &mut pips);
            let way = crate::human::legal::tap_way(g, o, c, gn, &pips, 0);
            let left = way.unwrap_or_else(|| pips.clone());
            (crate::engine::mana::symbol_generic(g, o, c, gn, &pips, &left), left)
        };
        let mut price = quote(g, 0);
        if per > 0 {
            let mut top = 0;
            while top < 30 {
                let (gn, pips) = quote(g, top + 1);
                if !mana::can_tap_to_pay_for(g, o, c, gn, &pips) {
                    break;
                }
                top += 1;
            }
            if top > 0 {
                let xs = choices::amount_choices(top as u32);
                let labels: Vec<String> = xs.iter().map(|x| format!("X = {x}")).collect();
                let prompt = format!("{}: choose X", g.db.get(c).name);
                let Some(k) = choices::choose(g, o, "choose", &prompt, &labels, Some("cancel"), None)? else {
                    return Ok(()); // backed out: not cast (not X = 0)
                };
                price = quote(g, xs[k] as i32);
            }
        }
        if !mana::tap_to_pay_for(g, o, c, price.0, &price.1)? {
            return Ok(());
        }
        if let Some(why) = crate::human::human::cast(g, o, c, "gy")? {
            crate::glog!(g, "    {}", why);
        }
        Ok(())
    })
}

/// --- gycast P2c: a person casts the counterspell they chose under Emet-Selch's trigger: the mana for its cost against the first
/// spell it can counter (less {2}) is tapped, then the cast is the one a counterspell from the hand makes (`human::human`:
/// which spell, how to pay, an alternative cost when the mana is short); a refusal keeps the permission unused
fn emet_person_counter(g: &mut Game, src: Src, o: PlayerId, c: CardId) -> Res {
    gycast::with_now(g, o, c, Some(src), |g| {
        let spell = crate::human::human::counter_cands(g, o, c).first().and_then(|it| it.card);
        let (gn, pips) = crate::engine::stack::counter_cost(g, c, spell, Some(o)).parts();
        let left = crate::human::legal::tap_way(g, o, c, gn, &pips, 0).unwrap_or_else(|| pips.clone());
        let gn = crate::engine::mana::symbol_generic(g, o, c, gn, &pips, &left);
        let pips = left;
        if !crate::human::mana::tap_to_pay_for(g, o, c, gn, &pips)? {
            return Ok(());
        }
        if let Some(why) = crate::human::human::cast_counterspell(g, o, c)? {
            crate::glog!(g, "    {}", why);
        }
        Ok(())
    })
}

/// --- gycast P2c: the AI's counterspell under Emet-Selch's trigger. The trigger is off the stack when it resolves, so a spell
/// still there is the one an opponent's life payment came with (Force of Will, a Phyrexian cost): the topmost spell of an
/// opponent that is worth countering (its importance to this seat at least the seat's counter threshold) and that a graveyard
/// counterspell can answer, cast with the permission set. True if it was cast. PROVISIONAL (no look-ahead, no roll)
fn emet_counter(g: &mut Game, o: PlayerId, src: PermId, c: CardId) -> Res<bool> {
    let Some((c, spell, id)) = emet_counter_card(g, o, src, &[c]) else { return Ok(false) };
    crate::glog!(g, "    {} counters {} from the graveyard (Emet-Selch)", g.player(o).name, g.db.get(spell).name);
    gycast::with_now(g, o, c, Some(src), |g| crate::engine::stack::cast_counter_spell(g, o, c, id))
}

/// the counterspell of `cs` the AI would cast now, the spell it answers and that spell's item
fn emet_counter_card(g: &mut Game, o: PlayerId, src: PermId, cs: &[CardId]) -> Option<(CardId, CardId, u32)> {
    use crate::engine::stack;
    let top = g
        .stack
        .iter()
        .rev()
        .find(|it| {
            it.kind == crate::state::StackKind::Spell && it.controller != o && it.card.is_some() && !it.countered
        })
        .cloned()?;
    let spell = top.card.unwrap();
    if !stack::counterable(g, &top) || stack::value_seen_by(g, o, &top) < stack::ai_counter_threshold(g, o) {
        return None;
    }
    for &c in cs {
        if !g.db.get(c).tag(crate::tag::Tag::Ctr) {
            continue;
        }
        let name = g.db.get(c).name.to_string();
        if gycast::with_now(g, o, c, Some(src), |g| stack::pick_counter_at(g, o, &top, Some(&name))) == Some(c) {
            return Some((c, spell, top.id));
        }
    }
    None
}

// ------------------------------------------------------------------ Lurrus and Noctis (the AI's options)
/// the AI's best graveyard cast under source `src` (Lurrus or Noctis): the card whose `card_utility` less the way's price is
/// highest. `post`: None is the end-of-turn window, where nothing here is cast (a permanent spell without flash is a sorcery
/// and Lurrus works on its controller's turn)
fn source_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>, noctis: bool) -> Res<Vec<Opt>> {
    if post.is_none() || crate::human::is_human(g, p) || g.perm(src).owner != p || g.active != Some(p) {
        return Ok(vec![]);
    }
    let cs: Vec<CardId> = g.player(p).gy.clone();
    let mut cands: Vec<(CardId, GyWay)> = vec![];
    for c in cs {
        for w in gycast::ways(g, p, c) {
            let mine = match w.way {
                Way::Lurrus(m) => !noctis && m == src,
                Way::Noctis(m) => noctis && m == src,
                _ => false,
            };
            if mine && gycast::ai_life_ok(g, p, &w) && !crate::ai::brain::special(g, c) {
                cands.push((c, w));
            }
        }
    }
    if cands.is_empty() {
        return Ok(vec![]);
    }
    let s = Situation::new(g, p);
    let mut best: Option<(f64, CardId, GyWay)> = None;
    for (c, w) in cands {
        let Some(x) = gycast::ai_x(g, p, c, &w) else { continue };
        let cost = gycast::price(g, p, c, x);
        if !crate::engine::cast::castable(g, p, c, "mgy") || !gycast::affordable(g, p, c, &cost) {
            continue;
        }
        let Some(u) = card_utility(g, p, &s, c) else { continue };
        let u = u - gycast::ai_penalty(g, c, &w);
        if best.as_ref().is_none_or(|b| u > b.0) {
            best = Some((u, c, w));
        }
    }
    let Some((u, c, w)) = best else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: u,
        label: format!("{} from the graveyard ({})", g.db.get(c).name, gycast::label(g, &w)),
        act: Some(Action::Ability { src, f: source_go, arg: c.0 as i64 }),
    }])
}

fn lurrus_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    source_options(g, src, p, post, false)
}

fn noctis_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    source_options(g, src, p, post, true)
}

/// cast the card under the permission of `src` (a Lurrus or a Noctis)
fn source_go(g: &mut Game, src: crate::ids::PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if g.perm(src).owner != p {
        return Ok(false);
    }
    let Some(w) =
        gycast::ways(g, p, c).into_iter().find(|w| matches!(w.way, Way::Lurrus(m) | Way::Noctis(m) if m == src))
    else {
        return Ok(false);
    };
    gycast::ai_cast(g, p, c, &w)
}

// ------------------------------------------------------------------ Rona
/// "You may cast this card from your graveyard by discarding two cards in addition to paying its other costs." The AI casts
/// her in a main phase when it has the cards to spare (the same worth test Demonic Embrace's discard uses)
fn rona_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || crate::human::is_human(g, p) || g.active != Some(p) {
        return Ok(vec![]);
    }
    let Some(w) = gycast::ways(g, p, c).into_iter().find(|w| w.way == Way::Rona) else { return Ok(vec![]) };
    let Some(x) = gycast::ai_x(g, p, c, &w) else { return Ok(vec![]) };
    let cost = gycast::price(g, p, c, x);
    if !crate::engine::cast::castable(g, p, c, "mgy")
        || !gycast::affordable(g, p, c, &cost)
        || gycast::extra_ok(g, p, &w).is_none()
    {
        return Ok(vec![]);
    }
    let s = Situation::new(g, p);
    let Some(u) = card_utility(g, p, &s, c) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: u - gycast::ai_penalty(g, c, &w),
        label: "Rona, Sheoldred's Faithful (graveyard, discarding two cards)".into(),
        act: Some(Action::Plan { f: rona_go, arg: c.0 as i64 }),
    }])
}

fn rona_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let Some(w) = gycast::ways(g, p, c).into_iter().find(|w| w.way == Way::Rona) else { return Ok(false) };
    gycast::ai_cast(g, p, c, &w)
}

// ------------------------------------------------------------------ Noctis and Tergrid's Lantern (a person only)
/// Noctis lets a person cast Tergrid's Lantern (the artifact back face of Tergrid, God of Fright, {3}{B}) from the graveyard
/// by paying 3 life; the Lantern enters with a finality counter. The card in the graveyard is Tergrid (the permanent is the
/// engine-made Lantern with Tergrid as its `phys`, as `opp_discard::lantern_go` makes it). The graveyard is Tergrid's, so
/// the price is the Lantern's {3}{B} as the base of the pipeline (`cost_of_alt`: Emet-Selch's {2} and every tax apply). The
/// AI never casts the back face of Tergrid (its policy, `opp_discard`), so only a person is offered it.
fn tergrid_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || !crate::human::is_human(g, p) || lantern_block(g, p, c).is_some() {
        return Ok(vec![]);
    }
    let Some(l) = g.db.id(crate::impls::opp_discard::LANTERN) else { return Ok(vec![]) };
    let cost = lantern_price(g, p, c, l);
    Ok(vec![Opt {
        utility: 1.0,
        label: format!(
            "Tergrid's Lantern ({}): the back face from the graveyard (Noctis: 3 life, finality counter)",
            crate::human::mana::cost_text(cost.generic(), cost.pips())
        ),
        act: Some(Action::Plan { f: lantern_gy_go, arg: c.0 as i64 }),
    }])
}

/// What p pays to cast Tergrid's Lantern from the graveyard card c: {3}{B} as the base of the pipeline, priced as the artifact
/// spell it is (the Lantern's card `l`, so Thalia's and the artifact taxes and reducers see an artifact, not Tergrid's
/// creature face), with Emet-Selch's {2} off for each of p's Emet-Selch: its hook asks where the card is, and `l` is in no
/// zone, so the reduction is applied here for the card in the graveyard (c), then the Trinisphere minimum again.
fn lantern_price(g: &Game, p: PlayerId, c: CardId, l: CardId) -> Cost {
    let cost = crate::engine::mana::cost_of_alt(g, p, l, 3, "B");
    let off = 2 * gycast::sources(g, p, EMET).len() as u32 * gycast::from_gy(g, p, c) as u32;
    let floor = match off > 0 && !g.hooks.is_empty() {
        true => crate::engine::hooks::max_min_cost(g, p, l) as u32,
        false => 0,
    };
    cost.reduced(off, floor)
}

/// why p can't cast the Lantern from the graveyard card c now (None: they can)
fn lantern_block(g: &Game, p: PlayerId, c: CardId) -> Option<&'static str> {
    use crate::engine::mana::{can_pay_life, can_pay_spell};
    let Some(l) = g.db.id(crate::impls::opp_discard::LANTERN) else { return Some("no Lantern") };
    if !gycast::from_gy(g, p, c) || !g.player(p).perms.iter().any(|&m| gycast::noctis_live(g, p, m)) {
        return Some("no Noctis");
    }
    let price = lantern_price(g, p, c, l);
    if !can_pay_life(g, p, 3)
        || !can_pay_spell(g, p, l, &price, false)
        || !crate::engine::cast::castable(g, p, l, "mgy")
    {
        return Some("can't pay");
    }
    None
}

fn lantern_gy_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    use crate::engine::zones::{Enter, enter};
    let c = CardId(arg as u16);
    if lantern_block(g, p, c).is_some() {
        return Ok(false);
    }
    let l = g.db.id(crate::impls::opp_discard::LANTERN).unwrap();
    let (gn, pips) = lantern_price(g, p, c, l).parts();
    let life = crate::engine::mana::phyrexian_life_with(g, p, l, "B", &pips);
    if !crate::engine::mana::pay_spell_with_life(g, p, l, gn, &pips, false, life.saturating_add(3))? {
        return Ok(false);
    }
    crate::impls::partials::remove_card(&mut g.player_mut(p).gy, c);
    let spent = crate::engine::cast::take_mana_record(g, p);
    crate::engine::life::lose_life(g, p, 3 + life, Some(p), "life", None)?;
    crate::engine::cast::put_mana_record(g, spent);
    g.player_mut(p).spells_this_turn += 1;
    crate::glog!(g, "  {} casts Tergrid's Lantern from the graveyard (Noctis)", g.player(p).name);
    // countered: the card (Tergrid) goes where the counter sends it, the graveyard for an ordinary counter
    let spell = crate::engine::stack::cast_begin(g, p, l, "mgy", crate::state::Ctx::default(), 3.0, vec![])?.of(c);
    let Some((who, _)) = crate::engine::stack::cast_finish(g, p, spell)? else { return Ok(true) };
    let taken = (who != p).then_some(p); // (taken: its new controller's permanent, still its owner's card)
    let m = enter(g, who, l, Enter { was_cast: true, sick: false, finality: true, orig: taken, ..Enter::default() })?;
    g.perm_mut(m).phys = Some(c);
    Ok(true)
}

// ------------------------------------------------------------------ Vohar, Bösium Strip, Dralnu
/// the instant or sorcery card of p's graveyard the AI would most like to cast if it could (`brain::gy_best`, weighed as
/// granted), with its worth and the generic mana its cast costs on top of an ability that has to be paid first
fn best_granted(g: &mut Game, p: PlayerId, cands: &[CardId], extra: u32) -> Res<Option<(f64, CardId)>> {
    let mut best: Option<(f64, CardId)> = None;
    for &c in cands {
        let cost = cost_of(g, p, c);
        if g.db.get(c).xcount == 0 && !can_pay(g, p, cost.generic() + extra, cost.pips(), false) {
            continue;
        }
        if g.db.get(c).xcount > 0 && !can_pay(g, p, extra + 1, "", false) {
            continue;
        }
        if let Some(u) = crate::ai::brain::gy_value(g, p, c)?
            && best.is_none_or(|b| u > b.0)
        {
            best = Some((u, c));
        }
    }
    Ok(best)
}

fn opt(utility: f64, label: &str, src: PermId, f: crate::hooks::AbilityFn, arg: i64) -> Opt {
    Opt { utility, label: label.into(), act: Some(Action::Ability { src, f, arg }) }
}

/// is `m` a creature of p that can use its {T} ability now
fn can_tap(g: &Game, m: PermId, p: PlayerId) -> bool {
    let x = g.perm(m);
    x.owner == p && x.on_bf && !x.phased && !x.tapped && !x.sick
}

/// a person names a card for Vohar or Dralnu (None: they cancel); the AI's pick was made when the option was built
fn person_pick(g: &Game, p: PlayerId, prompt: &str) -> Res<Option<CardId>> {
    let cs = gycast::spell_cards(g, p);
    if cs.is_empty() {
        return Ok(None);
    }
    let labels: Vec<String> = cs.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
    Ok(crate::human::choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)?.map(|k| cs[k]))
}

/// Vohar, Vodalian Desecrator: the loot (the AI taps him at a main phase with a library to draw from) and the sacrifice
fn vohar_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    // (a person is offered the abilities at instant speed too: `post` None on an opponent's turn; the AI's own are main-phase plays)
    let human = crate::human::is_human(g, p);
    if g.perm(src).owner != p || (!human && (post.is_none() || g.active != Some(p))) {
        return Ok(vec![]);
    }
    let mut out = vec![];
    if can_tap(g, src, p) && !g.player(p).library.is_empty() {
        out.push(opt(if post == Some(true) { 0.8 } else { 0.3 }, "Vohar: loot", src, vohar_loot, 0));
    }
    let sorcery_speed = vohar_sorcery_speed(g, p);
    if g.perm(src).on_bf && sorcery_speed && can_pay(g, p, 2, "", false) && !gycast::spell_cards(g, p).is_empty() {
        if crate::human::is_human(g, p) {
            out.push(opt(
                1.0,
                "Vohar: {2}, sacrifice: cast an instant or sorcery card from the graveyard",
                src,
                vohar_grant,
                -1,
            ));
        } else {
            let cs = gycast::spell_cards(g, p);
            if let Some((u, c)) = best_granted(g, p, &cs, 2)?
                && u - gycast::VOHAR_ACT_PEN > 0.0
            {
                out.push(opt(
                    u - gycast::VOHAR_ACT_PEN,
                    "Vohar: {2}, sacrifice: cast a card from the graveyard",
                    src,
                    vohar_grant,
                    c.0 as i64,
                ));
            }
        }
    }
    Ok(out)
}

/// "Activate only as a sorcery": p's own main phase with nothing on the stack (CR 602.5d)
fn vohar_sorcery_speed(g: &Game, p: PlayerId) -> bool {
    g.stack.is_empty() && crate::human::legal::sorcery_timing(g, p).is_none()
}

/// {T}: draw a card, then discard a card; if an instant or sorcery card was discarded, each opponent loses 1 life and you
/// gain 1 life. A copy of the ability (Rings of Brighthearth) does all of it again
fn vohar_loot(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !can_tap(g, src, p) {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    ability_run_w(
        g,
        p,
        Some(src),
        None,
        "draw, then discard (an instant or sorcery drains 1)",
        None,
        None,
        0.0,
        |g, _| {
            draw(g, p, 1, false)?;
            let mut gone = g.player(p).hand.clone();
            crate::engine::cast::discard_worst(g, p, 1)?;
            // what left the hand, counting a card of which another copy stays (the ids of two copies of a card are the same)
            for &c in &g.player(p).hand.clone() {
                if let Some(i) = gone.iter().position(|&x| x == c) {
                    gone.remove(i);
                }
            }
            if gone.iter().any(|&c| g.db.get(c).instant || g.db.get(c).sorcery) {
                for q in g.opps(p).collect::<Vec<_>>() {
                    lose_life(g, q, 1, Some(p), "drain", None)?;
                }
                gain(g, p, 1)?;
            }
            Ok(())
        },
    )?;
    Ok(true)
}

/// {2}, sacrifice Vohar: the card named may be cast from the graveyard this turn, exiled instead of reaching the graveyard
/// (activate only as a sorcery). The card is chosen before the cost is paid and checked again as the ability resolves
fn vohar_grant(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    if g.perm(src).owner != p || !g.perm(src).on_bf || !vohar_sorcery_speed(g, p) || !can_pay(g, p, 2, "", false) {
        return Ok(false);
    }
    let c = if arg >= 0 {
        CardId(arg as u16)
    } else {
        match person_pick(g, p, "Vohar: which instant or sorcery card may you cast from your graveyard this turn?")? {
            Some(c) => c,
            None => return Ok(false),
        }
    };
    if !gycast::spell_cards(g, p).contains(&c) {
        return Ok(false);
    }
    if !pay(g, p, 2, "", false)?.ok() {
        return Ok(false);
    }
    die(g, src, "sac")?; // the sacrifice is a cost
    // a copy of the ability (Rings of Brighthearth) names a card of its own
    ability_run_w(
        g,
        p,
        Some(src),
        None,
        "cast target instant or sorcery card from your graveyard this turn",
        None,
        None,
        0.0,
        |g, copy| {
            let c = if copy {
                match person_pick(
                    g,
                    p,
                    "Vohar (the copy): which instant or sorcery card may you cast from your graveyard this turn?",
                )? {
                    Some(c) => c,
                    None => return Ok(()),
                }
            } else {
                c
            };
            if !gycast::spell_cards(g, p).contains(&c) {
                return Ok(()); // it left the graveyard in response: nothing happens
            }
            let st = g.turn_stamp();
            let pl = g.player_mut(p);
            if pl.gy_grant.as_ref().map(|x| x.0) != Some(st) {
                pl.gy_grant = Some((st, vec![]));
            }
            pl.gy_grant.as_mut().unwrap().1.push(c);
            crate::glog!(g, "    {} may be cast from the graveyard this turn (Vohar)", g.db.get(c).name);
            Ok(())
        },
    )?;
    Ok(true)
}

/// Bösium Strip: {3}, {T}: until end of turn the top card of the graveyard may be cast while it is an instant or sorcery. The
/// AI activates it in a main phase when the top card is worth casting (PROVISIONAL `STRIP_ACT_PEN`)
fn strip_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let human = crate::human::is_human(g, p);
    let top = g.player(p).gy.last().copied();
    // (the ability has no condition on the top card: a person may activate it now and cast what is on top later; the AI
    // activates it for a card worth casting)
    let c = top.filter(|&c| g.db.get(c).instant || g.db.get(c).sorcery);
    if g.perm(src).owner != p || !can_tap_perm(g, src) || g.player(p).strip_turn == Some(g.turn_stamp()) {
        return Ok(vec![]);
    }
    if !crate::engine::mana::can_pay_tapping(g, p, &[src], 3, "") {
        return Ok(vec![]);
    }
    if human {
        // instant speed: a person may activate it on any turn
        return Ok(vec![opt(
            1.0,
            "Bösium Strip: cast instants and sorceries from the top of your graveyard",
            src,
            strip_go,
            0,
        )]);
    }
    if post.is_none() || g.active != Some(p) {
        return Ok(vec![]);
    }
    let Some(c) = c else { return Ok(vec![]) };
    match best_granted(g, p, &[c], 3)? {
        Some((u, _)) if u - gycast::STRIP_ACT_PEN > 0.0 => Ok(vec![opt(
            u - gycast::STRIP_ACT_PEN,
            "Bösium Strip: cast the top card of the graveyard",
            src,
            strip_go,
            0,
        )]),
        _ => Ok(vec![]),
    }
}

/// is `m` an untapped permanent of its controller's (an artifact: no summoning sickness)
fn can_tap_perm(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased && !x.tapped
}

/// --- gycast P2c: p's Bösium Strip that can be activated now ({3} payable, untapped, abilities on, not yet activated this turn) and
/// the counterspell on top of the graveyard it would turn into a castable card: the AI activates it in response to a spell
pub fn strip_counter(g: &Game, p: PlayerId) -> Option<(PermId, CardId)> {
    let pl = g.player(p);
    if pl.strip_turn == Some(g.turn_stamp()) || pl.gy.is_empty() {
        return None;
    }
    let top = *pl.gy.last()?;
    let d = g.db.get(top);
    if !(d.instant || d.sorcery) || !d.tag(crate::tag::Tag::Ctr) {
        return None;
    }
    // (the Strip is looked for before the payment planner runs: most seats have none)
    let m = gycast::sources(g, p, STRIP)
        .into_iter()
        .find(|&m| can_tap_perm(g, m) && !crate::cardcode::ability_locked(g, m, p))?;
    crate::engine::mana::can_pay_tapping(g, p, &[m], 3, "").then_some((m, top))
}

/// --- gycast P2c: the AI's activation of the Strip in response (its {3} and tap)
pub fn strip_activate(g: &mut Game, src: PermId, p: PlayerId) -> Res<bool> {
    strip_go(g, src, p, 0)
}

fn strip_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !can_tap_perm(g, src) || !can_pay(g, p, 3, "", false) {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_tapping(g, p, &[src], 3, "")? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    ability_run_w(
        g,
        p,
        Some(src),
        None,
        "cast instant and sorcery spells from the top of your graveyard this turn",
        None,
        None,
        0.0,
        |g, _| {
            g.player_mut(p).strip_turn = Some(g.turn_stamp());
            crate::glog!(
                g,
                "    {} may cast instants and sorceries from the top of the graveyard this turn (Bösium Strip)",
                g.player(p).name
            );
            Ok(())
        },
    )?;
    Ok(true)
}

/// Dralnu, Lich Lord: {T}: target instant or sorcery card in your graveyard gains flashback until end of turn, its cost its
/// mana cost (Snapcaster Mage's mark)
fn dralnu_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let human = crate::human::is_human(g, p);
    if !can_tap(g, src, p) || (!human && (post.is_none() || g.active != Some(p))) {
        return Ok(vec![]);
    }
    let cs = gycast::spell_cards(g, p);
    if cs.is_empty() {
        return Ok(vec![]);
    }
    if human {
        return Ok(vec![opt(1.0, "Dralnu: an instant or sorcery card gains flashback", src, dralnu_go, -1)]);
    }
    let marked = crate::impls::snapcaster::marked(g, p);
    let cs: Vec<CardId> = cs.into_iter().filter(|c| !marked.contains(c)).collect();
    match best_granted(g, p, &cs, 0)? {
        Some((u, c)) if u - gycast::DRALNU_ACT_PEN > 0.0 => Ok(vec![opt(
            u - gycast::DRALNU_ACT_PEN,
            "Dralnu: an instant or sorcery card gains flashback",
            src,
            dralnu_go,
            c.0 as i64,
        )]),
        _ => Ok(vec![]),
    }
}

fn dralnu_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    if !can_tap(g, src, p) {
        return Ok(false);
    }
    let c = if arg >= 0 {
        CardId(arg as u16)
    } else {
        match person_pick(g, p, "Dralnu: which instant or sorcery card gains flashback this turn (its mana cost)?")? {
            Some(c) => c,
            None => return Ok(false),
        }
    };
    if !gycast::spell_cards(g, p).contains(&c) {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    // a copy of the ability (Rings of Brighthearth) names a card of its own
    ability_run_w(
        g,
        p,
        Some(src),
        None,
        "target instant or sorcery card gains flashback until end of turn",
        None,
        None,
        0.0,
        |g, copy| {
            let c = if copy {
                match person_pick(
                    g,
                    p,
                    "Dralnu (the copy): which instant or sorcery card gains flashback this turn (its mana cost)?",
                )? {
                    Some(c) => c,
                    None => return Ok(()),
                }
            } else {
                c
            };
            if !gycast::spell_cards(g, p).contains(&c) {
                return Ok(());
            }
            let st = g.turn_stamp();
            let pl = g.player_mut(p);
            if pl.fb_grant.as_ref().map(|x| x.0) != Some(st) {
                pl.fb_grant = Some((st, vec![]));
            }
            let cs = &mut pl.fb_grant.as_mut().unwrap().1;
            if !cs.contains(&c) {
                cs.push(c);
            }
            crate::glog!(g, "    {} gains flashback this turn (Dralnu)", g.db.get(c).name);
            Ok(())
        },
    )?;
    Ok(true)
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, EMET)?;
    c.cost = Some(emet_cost);
    c.lose_life = Some(emet_lose);
    at_once(c, Event::LoseLife, true);
    r.card(db, VOHAR)?.options = Some(vohar_options);
    r.card(db, STRIP)?.options = Some(strip_options);
    r.card(db, DRALNU)?.options = Some(dralnu_options);
    r.card(db, LURRUS)?.options = Some(lurrus_options);
    r.card(db, NOCTIS)?.options = Some(noctis_options);
    r.card(db, RONA)?.gy_options = Some(rona_options);
    r.card(db, "Tergrid, God of Fright // Tergrid's Lantern")?.gy_options = Some(tergrid_options);
    Ok(())
}
