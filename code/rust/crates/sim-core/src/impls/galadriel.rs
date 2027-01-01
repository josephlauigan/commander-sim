//! Python's `cards/impl/galadriel.py`: Galadriel, Light of Valinor (your Bant Rebels deck, key `galadriel`).
//!
//! - Galadriel's Alliance trigger: each other creature entering picks a mode not yet chosen this turn ({G}{G}{G}, a
//!   +1/+1 counter on each creature you control, or scry 2 and draw).
//! - The Rebel chain: Ramosian Sergeant, Lieutenant, Captain and Commander, Defiant Vanguard and Lin Sivvi search for
//!   a Rebel permanent card with a mana value cap and put it onto the battlefield; Ramosian Revivalist returns one
//!   from the graveyard. Maskwood Nexus makes every creature card you own a Rebel (and every other type).
//! - Creature types: Kindred Discovery, Door of Destinies, Patchwork Banner, Vanquisher's Banner and Secluded
//!   Courtyard name a type as they enter.
//! - The other cards that need code: Panharmonicon, Abduction, Bribery, Crackdown, Mangara, Tocasia's Welcome, Voice
//!   of Resurgence, Eerie Interlude, Flicker, Planar Genesis, Return to Dust, Unbreakable Formation, Lawbringer,
//!   Lightbringer, Ballista Squad, Errant Doomsayers, Whipcorder, Knight of the Holy Nimbus, Cho-Manno, Amrou
//!   Seekers, Elvish Archdruid, Springleaf Drum, Grand Coliseum (Cho-Manno, Amrou Seekers, the Gliders, Jhovall
//!   Queen, Grand Coliseum and the searchers' `noatk` are tags: nothing to port).
//! - The AI: cast priorities, which Rebel to fetch, protection and wipe responses, answers when attacked, the
//!   tappers before an opponent's combat.
//!
//! Not ported: `galadriel_abilities` (it returns False, and only Python's old-mode main loop calls it; the Rust has no
//! old mode). The person's choices (practice mode) are in `human/cards.rs` and the `human_of` branches. Other modules' functions it uses
//! (marchesa.best_steal / steal, zur.guildmage_target / rootborn, t2.blink / blink_value) are re-exported at the end
//! of this file.

use super::partials::at_once;
use crate::ai::decks::protect_response;
use crate::cards::{CardDb, Colors, Types};
use crate::engine::cast::cast_card;
use crate::engine::mana::{can_pay, pay, restr_ok, total_mana};
use crate::engine::pool::Kind;
use crate::engine::pool::Restr;
use crate::engine::removal::apply_removal;
use crate::engine::repl;
use crate::engine::stack::{ability_window, ability_window_card, trigger_window};
use crate::engine::tutors::card_worth;
use crate::engine::values::{
    ALL_TYPES, card_name, colors_of, epow, etgh, has_type, is_artifact_perm, maskwood as maskwood_on, once_per_turn,
    protected_from, pval, subtypes, untargetable,
};
use crate::engine::zones::{
    Enter, Tokens, Zone, die, draw, enter, leave, make_tokens, max_by, searchable, to_zone_card,
};
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt, Registry, Src};
use crate::human::{cards, choices, human_of};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, DataKey, Game, Step, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

// ------------------------------------------------------------------ helpers
/// galadriel.named: p's first permanent of this name, not phased out
pub fn named(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| !g.perm(m).phased && card_name(g, m) == Some(name))
}

/// the first of xs with the highest key (Python's `max(xs, key=..)` for tuple keys)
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

/// the first of xs with the lowest key (Python's `min(xs, key=..)` for tuple keys)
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

/// `m in p.perms`
fn controls(g: &Game, p: PlayerId, m: PermId) -> bool {
    g.perm(m).on_bf && g.perm(m).owner == p
}

/// `m in m.owner.perms`
fn on_bf(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf
}

fn name_of(g: &Game, m: PermId) -> Sym {
    g.perm(m).name
}

fn pname(g: &Game, p: PlayerId) -> Sym {
    g.player(p).name
}

/// remove the first copy of c (Python's `list.remove`)
fn remove_first(v: &mut Vec<CardId>, c: CardId) -> bool {
    match v.iter().position(|&x| x == c) {
        Some(i) => {
            v.remove(i);
            true
        }
        None => false,
    }
}

/// `g.eot_kw.setdefault(id(m), set()).add(kw)`
fn add_kw(g: &mut Game, m: PermId, kw: Sym) {
    let k = &mut g.perm_mut(m).eot_kw;
    if !k.contains(&kw) {
        k.push(kw);
    }
}

fn ability(utility: f64, label: String, src: PermId, f: crate::hooks::AbilityFn, arg: i64) -> Opt {
    Opt { utility, label, act: Some(Action::Ability { src, f, arg }) }
}

fn in_main(g: &Game) -> bool {
    matches!(g.step, Step::Main1 | Step::Main2)
}

/// the enters hook that does nothing: it makes the card's code live (Python's `CI.live`)
fn live(_g: &mut Game, _src: Src, _p: PlayerId, _m: PermId) -> Res {
    Ok(())
}

// ================================================================== creature types
/// galadriel.card_is: is card c (in p's library, hand or graveyard) of creature type t
pub fn card_is(g: &Game, p: PlayerId, c: CardId, t: &str) -> bool {
    let d = g.db.get(c);
    d.has_subtype(t) || d.has_kw("changeling") || (d.creature && maskwood_on(g, p))
}

/// the last choice of a person's creature-type list: opens every creature type (Cavern of Souls, Kindred Dominance)
pub const OTHER_TYPE: &str = "another creature type (the full list)";

/// galadriel.type_counts: the creature types of p's creature cards (hand, library, graveyard, battlefield, commander),
/// in the order first seen. Python counts with a Counter over each card's subtypes, a frozenset whose order is the
/// string hash's (it differs from run to run): here each card's printed order.
fn type_counts(g: &Game, p: PlayerId) -> Vec<(Sym, i32)> {
    let pl = g.player(p);
    let mut zones: Vec<CardId> = pl.hand.iter().chain(pl.library.iter()).chain(pl.gy.iter()).copied().collect();
    zones.extend(pl.perms.iter().filter(|&&m| g.is_creature(m)).filter_map(|&m| g.perm(m).cd));
    zones.push(pl.cmd);
    let mut n: Vec<(Sym, i32)> = vec![];
    for c in zones {
        let d = g.db.get(c);
        if !d.creature {
            continue;
        }
        for t in d.subtypes.iter() {
            let t = intern(t);
            match n.iter_mut().find(|x| x.0 == t) {
                Some(x) => x.1 += 1,
                None => n.push((t, 1)),
            }
        }
    }
    n
}

/// galadriel.choose_type: the creature type a permanent names as it enters: the AI names its deck's main type. A person
/// chooses.
pub fn choose_type(g: &Game, p: PlayerId, what: &str) -> Res<Sym> {
    let counts = type_counts(g, p);
    if human_of(g, p).is_some() {
        // Counter.most_common(12): by count, descending; ties keep the order first seen
        let mut ts: Vec<Sym> = {
            let mut v: Vec<&(Sym, i32)> = counts.iter().collect();
            v.sort_by(|a, b| b.1.cmp(&a.1));
            v.into_iter().take(12).map(|x| x.0).collect()
        };
        if ts.is_empty() {
            ts.push("human");
        }
        let n = |t: Sym| counts.iter().find(|x| x.0 == t).map_or(0, |x| x.1);
        let mut labels: Vec<String> =
            ts.iter().map(|&t| format!("{} ({} of your creature cards)", title(t), n(t))).collect();
        labels.push(OTHER_TYPE.to_string());
        let k = choices::choose_one(g, p, "choose", &format!("{what}: choose a creature type"), &labels)?;
        if k < ts.len() {
            return Ok(ts[k]);
        }
        // any creature type: every one on a creature card in the card database, A to Z
        let mut all: Vec<Sym> =
            g.db.iter().filter(|d| d.creature).flat_map(|d| d.subtypes.iter().map(|t| intern(t))).collect();
        all.sort_unstable();
        all.dedup();
        let labels: Vec<String> = all.iter().map(|&t| title(t)).collect();
        let k = choices::choose_one(g, p, "choose", &format!("{what}: choose any creature type"), &labels)?;
        return Ok(all[k]);
    }
    let mut on_bf: Vec<(Sym, i32)> = vec![];
    for &m in &g.player(p).perms {
        if !g.is_creature(m) {
            continue;
        }
        let mut seen: Vec<Sym> = vec![];
        for t in subtypes(g, m) {
            if seen.contains(&t) {
                continue; // Python's subtypes is a set
            }
            seen.push(t);
            match on_bf.iter_mut().find(|x| x.0 == t) {
                Some(x) => x.1 += 1,
                None => on_bf.push((t, 1)),
            }
        }
    }
    let bf = |t: Sym| on_bf.iter().find(|x| x.0 == t).map_or(0, |x| x.1);
    Ok(first_max(&counts, |x| x.1 + 2 * bf(x.0)).map_or("human", |x| x.0))
}

/// galadriel.ctype: the creature type a permanent named
pub fn ctype(g: &Game, m: PermId) -> Option<Sym> {
    match g.perm(m).data.get(DataKey::Ctype) {
        Some(Val::Str(s)) => Some(*s),
        _ => None,
    }
}

/// galadriel._name_type (AS_ENTERS of Kindred Discovery, Door of Destinies, Patchwork Banner, Vanquisher's Banner)
fn name_type(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    let name = g.perm(m).cd.map_or("", |c| &*g.db.get(c).name).to_string();
    let t = choose_type(g, p, &name)?;
    g.perm_mut(m).data.set(DataKey::Ctype, Val::Str(t));
    crate::glog!(g, "    {} names {}", name, title(t));
    g.selfpt = true; // the Banners and the Door change creatures' size
    Ok(())
}

/// Python's `str.title()` for a creature type
fn title(t: &str) -> String {
    let mut out = String::new();
    let mut up = true;
    for ch in t.chars() {
        if up {
            out.extend(ch.to_uppercase());
        } else {
            out.push(ch);
        }
        up = !ch.is_alphabetic();
    }
    out
}

/// galadriel.typed_pt (common.CREATURE_PT): the Banners (+1/+1) and Door of Destinies (+1/+1 per charge counter) for
/// creatures of the named type
fn typed_pt(g: &Game, m: PermId) -> (i32, i32) {
    let mut b = 0;
    for &x in &g.player(g.perm(m).owner).perms {
        let px = g.perm(x);
        let Some(c) = px.cd else { continue };
        let n = &*g.db.get(c).name;
        if px.phased || !matches!(n, "Patchwork Banner" | "Vanquisher's Banner" | "Door of Destinies") {
            continue;
        }
        let Some(t) = ctype(g, x) else { continue };
        if !has_type(g, m, t) {
            continue;
        }
        b += if n == "Door of Destinies" { px.data.int(DataKey::Charge) as i32 } else { 1 };
    }
    (b, b)
}

/// Door of Destinies: names a creature type as it enters; a charge counter for each spell of that type you cast;
/// creatures of that type get +1/+1 per counter
fn door(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let t = ctype(g, src);
    let Some(t) = t else { return Ok(()) };
    if caster != g.perm(src).owner || !card_is(g, caster, c, t) {
        return Ok(());
    }
    if !trigger_window(g, caster, Some(src), "a charge counter", None)? {
        return Ok(());
    }
    let n = g.perm(src).data.int(DataKey::Charge);
    g.perm_mut(src).data.set(DataKey::Charge, Val::Int(n + 1));
    Ok(())
}

/// Vanquisher's Banner: names a creature type as it enters: those creatures get +1/+1, and you draw a card for each
/// creature spell of that type you cast
fn vanquisher(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let Some(t) = ctype(g, src) else { return Ok(()) };
    if caster != g.perm(src).owner || !g.db.get(c).creature || !card_is(g, caster, c, t) {
        return Ok(());
    }
    if trigger_window(g, caster, Some(src), "draw a card", None)? {
        draw(g, caster, 1, false)?;
    }
    Ok(())
}

/// Secluded Courtyard: any colour only for creature spells of the named type (and abilities of those creatures)
fn courtyard_cols(g: &Game, p: PlayerId, l: PermId) -> Colors {
    let t = match g.perm(l).data.get(DataKey::Ctype) {
        Some(Val::Str(s)) => Some(*s),
        _ => None,
    };
    if let Some(t) = t
        && (restr_ok(g, p, Restr::CreatureType(t))
            || crate::engine::mana::ability_of(g, p)
                .is_some_and(|m| g.is_creature(m) && crate::engine::values::has_type(g, m, t)))
    {
        return Colors::ALL;
    }
    Colors::NONE
}

/// Secluded Courtyard names a creature type as it enters
fn courtyard_etb(g: &mut Game, p: PlayerId, l: PermId) -> Res {
    let t = choose_type(g, p, "Secluded Courtyard")?;
    g.perm_mut(l).data.set(DataKey::Ctype, Val::Str(t));
    crate::glog!(g, "    Secluded Courtyard names {}", title(t));
    Ok(())
}

/// galadriel.shapeshifter (Maskwood Nexus): a 2/2 blue Shapeshifter with changeling (every creature type)
pub fn shapeshifter(g: &mut Game, p: PlayerId) -> Res {
    let spec = Tokens {
        tgh: Some(2),
        color: Some(Colors::from_letters("U")),
        types: vec!["shapeshifter"],
        ..Tokens::new(1, 2)
    };
    for x in make_tokens(g, p, spec)? {
        let xm = g.perm_mut(x);
        xm.data.set(DataKey::Kws, Val::List(vec![Val::Str("changeling")]));
        for t in ALL_TYPES.iter().copied().chain(["rebel", "shapeshifter"]) {
            if !xm.ttypes.contains(&t) {
                xm.ttypes.push(t);
            }
        }
    }
    Ok(())
}

/// Maskwood Nexus: your creatures, creature spells and creature cards are every creature type; {3}, {T}: a 2/2 blue
/// Shapeshifter with changeling, with spare mana at an opponent's end step
fn maskwood_ai(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if p != x.owner
        || x.tapped
        || x.phased
        || post.is_some()
        || g.active == Some(p)
        || !crate::engine::mana::can_pay_tapping(
            g,
            p,
            &[src],
            crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 3, 0),
            "",
        )
    {
        return Ok(vec![]);
    }
    Ok(vec![ability(1.6 + fetch_bonus(g, p), "Maskwood Nexus: a Shapeshifter".into(), src, maskwood_go, 0)])
}

fn maskwood_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    let cost = crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 3, 0); // Forensic Gadgeteer
    if g.perm(src).tapped || !can_pay(g, p, cost, "", false) {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_tapping(g, p, &[src], cost, "")? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    crate::glog!(g, "  {} activates Maskwood Nexus", pname(g, p));
    if ability_window(g, p, Some(src), "a 2/2 Shapeshifter", None, None)? {
        shapeshifter(g, p)?;
    }
    Ok(true)
}

// ================================================================== Galadriel, Light of Valinor
const MODES: [Sym; 3] = ["mana", "counters", "draw"];

fn mode_text(m: &str) -> &'static str {
    match m {
        "mana" => "add {G}{G}{G}",
        "counters" => "a +1/+1 counter on each creature you control",
        _ => "scry 2, then draw a card",
    }
}

/// galadriel._chosen: the modes chosen this turn
pub fn chosen(g: &Game, src: PermId) -> Vec<Sym> {
    match g.perm(src).data.get(DataKey::Alliance) {
        Some(Val::List(v)) if v.first() == Some(&Val::Stamp(g.turn_stamp())) => {
            v[1..].iter().filter_map(|x| if let Val::Str(s) = x { Some(*s) } else { None }).collect()
        }
        _ => vec![],
    }
}

/// galadriel.alliance_value: what each mode is worth to p now
pub fn alliance_value(g: &Game, p: PlayerId, mode: &str) -> f64 {
    let cre = g.player(p).perms.iter().filter(|&&m| g.is_creature(m) && !g.perm(m).phased).count();
    if mode == "counters" {
        let early = g.active == Some(p) && matches!(g.step, Step::Start | Step::Main1);
        return 0.9 * cre as f64 + if early { 0.8 } else { 0.0 };
    }
    if mode == "draw" {
        return 2.6;
    }
    if g.active != Some(p) || !in_main(g) {
        return 0.2;
    }
    let have = total_mana(g, p, false);
    let want = g.player(p).hand.iter().any(|&c| {
        let d = g.db.get(c);
        // 'G' not in c.pips.replace('G', '', 3): at most three green pips
        !d.land && d.cmc > have && d.cmc <= have + 3 && d.pips.chars().filter(|&x| x == 'G').count() <= 3
    });
    if want { 3.2 } else { 0.6 }
}

/// Alliance: whenever another creature you control enters, choose one that hasn't been chosen this turn: {G}{G}{G},
/// a +1/+1 counter on each creature you control, or scry 2 and draw (the AI weighs them). A person chooses the
/// mode (and the mana goes to their pool).
fn alliance(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m == src || g.perm(m).owner != o || !g.is_creature(m) || !controls(g, o, src) || g.perm(src).phased {
        return Ok(());
    }
    if chosen(g, src).len() >= MODES.len() {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "Alliance", None)? {
        return Ok(());
    }
    let done = chosen(g, src);
    let left: Vec<Sym> = MODES.iter().copied().filter(|k| !done.contains(k)).collect();
    if left.is_empty() {
        return Ok(());
    }
    let hum = human_of(g, o).is_some();
    let mode = if hum {
        let labels: Vec<String> = left.iter().map(|&x| mode_text(x).to_string()).collect();
        let prompt = format!("Galadriel (Alliance, {} entered): choose one", g.perm(m).name);
        left[choices::choose_one(g, o, "choose", &prompt, &labels)?]
    } else {
        first_max(&left, |x| alliance_value(g, o, x)).unwrap()
    };
    let mut v = vec![Val::Stamp(g.turn_stamp())];
    v.extend(done.iter().map(|&x| Val::Str(x)));
    v.push(Val::Str(mode));
    g.perm_mut(src).data.set(DataKey::Alliance, Val::List(v));
    let turns = g.player(o).turns;
    g.player_mut(o).milestone.entry("alliance").or_insert(turns);
    g.player_mut(o).stat(intern(&format!("alliance_{mode}")), 1);
    crate::glog!(g, "    Galadriel (Alliance): {}", mode_text(mode));
    match mode {
        "mana" if hum => g.player_mut(o).pool.add('G', 3),
        "mana" => g.player_mut(o).mana.add(Kind::G, 3),
        "counters" => {
            for x in g.player(o).perms.clone() {
                if g.is_creature(x) && !g.perm(x).phased {
                    repl::put_plus(g, x, 1);
                }
            }
        }
        _ => {
            crate::cardcode::scry(g, o, 2, false)?;
            draw(g, o, 1, false)?;
        }
    }
    Ok(())
}

// ================================================================== Panharmonicon
/// a triggered ability of your permanents that an artifact or creature entering sets off triggers an additional
/// time (card code, the ability language, the engine's enters tags, Cathars' Crusade). A land that is a creature or an
/// artifact is one: its landfall too ("landfall", with the land; with no land nothing entered that it can ask about)
fn panharmonicon(g: &Game, src: Src, p: PlayerId, kind: Sym, x: Option<PermId>) -> i32 {
    let s = g.perm(src);
    if !matches!(kind, "etb" | "landfall") || p != s.owner || s.phased {
        return 0;
    }
    let Some(m) = x else { return (kind == "etb") as i32 }; // ("etb", None): an artifact token entering (`repl::trigger_copies`)
    (g.is_creature(m) || is_artifact_perm(g, m)) as i32
}

// ================================================================== the Rebel searchers
/// galadriel.SEARCHERS: (activation cost, mana value cap)
const SEARCHERS: [(&str, u32, u32); 5] = [
    ("Ramosian Sergeant", 3, 2),
    ("Ramosian Lieutenant", 4, 3),
    ("Ramosian Captain", 5, 4),
    ("Defiant Vanguard", 5, 4),
    ("Ramosian Commander", 6, 5),
];
const LIN: &str = "Lin Sivvi, Defiant Hero";

fn searcher(name: &str) -> Option<(u32, u32)> {
    SEARCHERS.iter().find(|x| x.0 == name).map(|x| (x.1, x.2))
}

/// galadriel.rebel_cards: Rebel permanent cards with mana value cap or less
pub fn rebel_cards(g: &Game, p: PlayerId, cards: &[CardId], cap: u32) -> Vec<CardId> {
    cards
        .iter()
        .copied()
        .filter(|&c| {
            let d = g.db.get(c);
            d.perm && !d.land && d.cmc <= cap && card_is(g, p, c, "rebel")
        })
        .collect()
}

/// galadriel.rebel_value: how much the AI wants Rebel c on the battlefield now
pub fn rebel_value(g: &Game, p: PlayerId, c: CardId) -> f64 {
    let d = g.db.get(c);
    let n = &*d.name;
    let pl = g.player(p);
    let on_bf = |name: &str| pl.perms.iter().any(|&m| card_name(g, m) == Some(name));
    let searchers =
        pl.perms.iter().filter(|&&m| card_name(g, m).is_some_and(|x| searcher(x).is_some() || x == LIN)).count() as f64;
    let opp_col = |ch: char| {
        g.opps(p)
            .flat_map(|q| g.player(q).perms.iter().copied())
            .any(|m| g.is_creature(m) && pval(g, m) >= 3.0 && colors_of(g, m).has(ch))
    };
    if on_bf(n) && d.tag(Tag::Leg) {
        return 0.0;
    }
    if n == LIN {
        return 9.0;
    }
    if searcher(n).is_some() {
        let base = match n {
            "Ramosian Commander" => 7.0,
            "Ramosian Captain" => 6.0,
            "Defiant Vanguard" => 5.5,
            "Ramosian Lieutenant" => 5.0,
            _ => 3.5,
        };
        return base - 1.2 * (searchers - 1.0).max(0.0) - if on_bf(n) { 1.5 } else { 0.0 };
    }
    match n {
        "Lawbringer" => return if opp_col('R') { 6.5 } else { 1.5 },
        "Lightbringer" => return if opp_col('B') { 6.5 } else { 1.5 },
        "Nightwind Glider" => return 3.5 + if opp_col('B') { 1.0 } else { 0.0 },
        "Thermal Glider" => return 3.5 + if opp_col('R') { 1.0 } else { 0.0 },
        "Ramosian Revivalist" => {
            return 3.5 + if rebel_cards(g, p, &pl.gy, 5).is_empty() { 0.0 } else { 2.0 };
        }
        "Jhovall Queen" => 5.0,
        "Ballista Squad" | "Cho-Manno, Revolutionary" | "Mirror Entity" => 4.5,
        "Whipcorder" => 4.0,
        "Knight of the Holy Nimbus" => 3.5,
        "Amrou Seekers" | "Errant Doomsayers" => 3.0,
        _ => card_worth(g, p, c, false) / 12.0,
    }
}

const ENTER_PAYOFFS: [&str; 11] = [
    "Galadriel, Light of Valinor",
    "Cathars' Crusade",
    "Welcoming Vampire",
    "Tocasia's Welcome",
    "Mentor of the Meek",
    "Kindred Discovery",
    "Panharmonicon",
    "Vanquisher's Banner",
    "Patchwork Banner",
    "Door of Destinies",
    "Elvish Archdruid",
];

/// galadriel.fetch_bonus: what a creature entering is worth beyond itself here: each payoff on the battlefield
pub fn fetch_bonus(g: &Game, p: PlayerId) -> f64 {
    0.6 * g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| !g.perm(m).phased && card_name(g, m).is_some_and(|n| ENTER_PAYOFFS.contains(&n)))
        .count() as f64
}

/// galadriel.fetch_u: the AI's utility for putting a card worth v onto the battlefield for free: like casting it (a
/// card more), plus the enters payoffs
fn fetch_u(g: &Game, p: PlayerId, v: f64) -> f64 {
    3.5 + 0.6 * v + fetch_bonus(g, p)
}

/// galadriel.best_rebel: the Rebel the AI would take (from the library, or from `zone`)
fn best_rebel(g: &Game, p: PlayerId, cap: u32, zone: Option<&[CardId]>) -> Option<CardId> {
    let pool = match zone {
        Some(z) => z.to_vec(),
        None => searchable(g, p),
    };
    let cs = rebel_cards(g, p, &pool, cap);
    first_max(&cs, |c| (rebel_value(g, p, c), g.db.get(c).cmc))
}

/// galadriel.put_rebel: search (or, from the graveyard, return) a Rebel permanent card with mana value cap or less onto
/// the battlefield: you pick; the AI takes the most useful one.
pub fn put_rebel(g: &mut Game, p: PlayerId, src: &str, cap: u32, from_gy: bool) -> Res<Option<PermId>> {
    let c = if from_gy {
        let cs = rebel_cards(g, p, &g.player(p).gy, cap);
        let c = if human_of(g, p).is_some() {
            if cs.is_empty() {
                crate::glog!(g, "    {}: no Rebel to find", src);
                return Ok(None);
            }
            let labels: Vec<String> =
                cs.iter().map(|&c| format!("{} (mana value {})", g.db.get(c).name, g.db.get(c).cmc)).collect();
            let prompt = format!("{src}: put which Rebel (mana value {cap} or less) onto the battlefield?");
            choices::choose(g, p, "search", &prompt, &labels, Some("find nothing"), None)?.map(|k| cs[k])
        } else {
            first_max(&cs, |c| (rebel_value(g, p, c), g.db.get(c).cmc))
        };
        if let Some(c) = c {
            remove_first(&mut g.player_mut(p).gy, c);
        }
        c
    } else {
        let rebel = |g: &Game, c: CardId| !rebel_cards(g, p, &[c], cap).is_empty();
        let prompt = format!("{src}: put which Rebel (mana value {cap} or less) onto the battlefield?");
        let got = crate::engine::zones::search_cards(g, p, 1, &prompt, &rebel, &mut |g, cs| {
            first_max(cs, |c| (rebel_value(g, p, c), g.db.get(c).cmc)).into_iter().collect()
        })?;
        got.first().copied()
    };
    // (`search_cards` took the card out of the library and shuffled it, found or not)
    let Some(c) = c else { return Ok(None) };
    crate::glog!(g, "    {} puts {} onto the battlefield", src, g.db.get(c).name);
    g.player_mut(p).stat("rebels_fetched", 1);
    Ok(Some(enter(g, p, c, Enter::default())?))
}

/// galadriel.ability_locked: an Aura stops src's activated abilities, or its abilities are off
fn ability_locked(g: &Game, m: PermId) -> bool {
    (!g.auras.is_empty() && crate::cardcode::locked(g, m, "noact")) || g.perm(m).neutered
}

/// galadriel._searcher_ok: src can use its {T} ability now
fn searcher_ok(g: &Game, p: PlayerId, src: PermId) -> bool {
    let x = g.perm(src);
    p == x.owner && x.on_bf && !x.phased && !x.tapped && !x.sick && !ability_locked(g, src)
}

/// galadriel._when_ok: the AI's timing: your main phases, or an opponent's end step (post None)
fn when_ok(g: &Game, p: PlayerId, post: Option<bool>) -> bool {
    !(post.is_none() && g.active == Some(p))
}

/// {cost}, {T}: search for a Rebel permanent card with mana value cap or less and put it onto the battlefield (the AI
/// at an opponent's end step or in its main phases): Ramosian Sergeant, Lieutenant, Captain, Commander, Defiant
/// Vanguard
fn searcher_opts(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let name = name_of(g, src);
    let Some((cost, cap)) = searcher(name) else { return Ok(vec![]) };
    if !searcher_ok(g, p, src) || !when_ok(g, p, post) || !crate::engine::mana::can_pay_tapping(g, p, &[src], cost, "")
    {
        return Ok(vec![]);
    }
    let Some(c) = best_rebel(g, p, cap, None) else { return Ok(vec![]) };
    let v = rebel_value(g, p, c);
    Ok(vec![ability(fetch_u(g, p, v), format!("{name}: fetch {}", g.db.get(c).name), src, searcher_go, 0)])
}

fn searcher_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    let name = name_of(g, src);
    let Some((cost, cap)) = searcher(name) else { return Ok(false) };
    if !searcher_ok(g, p, src) || !can_pay(g, p, cost, "", false) {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_tapping(g, p, &[src], cost, "")? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    crate::glog!(g, "  {} activates {}", pname(g, p), name);
    if ability_window(g, p, Some(src), &format!("search for a Rebel (mana value {cap} or less)"), None, None)? {
        put_rebel(g, p, name, cap, false)?;
    }
    Ok(true)
}

/// Lin Sivvi, Defiant Hero: {X}, {T}: a Rebel permanent card with mana value X or less onto the battlefield; {3}: a
/// Rebel card from your graveyard to the bottom of your library
fn lin(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let mut out = vec![];
    if searcher_ok(g, p, src) && when_ok(g, p, post) {
        let have = total_mana(g, p, false);
        if let Some(c) = best_rebel(g, p, have, None) {
            let x = g.db.get(c).cmc;
            let v = rebel_value(g, p, c);
            out.push(ability(
                fetch_u(g, p, v),
                format!("Lin Sivvi (X = {x}): fetch {}", g.db.get(c).name),
                src,
                lin_go,
                x as i64,
            ));
        }
    }
    if p == g.perm(src).owner
        && post == Some(true)
        && !ability_locked(g, src)
        && crate::engine::mana::can_pay_tapping(g, p, &[src], 3, "")
    {
        let gy = rebel_cards(g, p, &g.player(p).gy, 99);
        if !gy.is_empty() && rebel_cards(g, p, &g.player(p).library, 99).is_empty() {
            let c2 = max_by(&gy, |c| rebel_value(g, p, c)).unwrap();
            out.push(ability(
                0.4,
                format!("Lin Sivvi: {} back to the library", g.db.get(c2).name),
                src,
                lin_back,
                c2.0 as i64,
            ));
        }
    }
    Ok(out)
}

fn lin_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let x = arg as u32;
    if !searcher_ok(g, p, src) || !can_pay(g, p, x, "", false) {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_tapping(g, p, &[src], x, "")? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    crate::glog!(g, "  {} activates Lin Sivvi, X = {x}", pname(g, p));
    if ability_window(g, p, Some(src), &format!("search for a Rebel (mana value {x} or less)"), None, None)? {
        put_rebel(g, p, "Lin Sivvi", x, false)?;
    }
    Ok(true)
}

fn lin_back(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let c2 = CardId(arg as u16);
    if !g.player(p).gy.contains(&c2) || !can_pay(g, p, 3, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 3, "", false)?.ok() {
        return Ok(false);
    }
    let n = g.db.get(c2).name.clone();
    crate::glog!(g, "  {} activates Lin Sivvi: {} to the bottom of the library", pname(g, p), n);
    if ability_window(g, p, Some(src), &format!("put {n} on the bottom of the library"), None, None)?
        && g.player(p).gy.contains(&c2)
    {
        remove_first(&mut g.player_mut(p).gy, c2);
        g.player_mut(p).library.insert(0, c2);
    }
    Ok(true)
}

/// Ramosian Revivalist: {6}, {T}: return target Rebel permanent card with mana value 5 or less from your graveyard to the
/// battlefield. The AI picks the target as it activates (rule 602.2b: it is in the option's argument); the ability
/// does nothing if that card has left the graveyard by the time it resolves.
fn revivalist(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !searcher_ok(g, p, src) || !when_ok(g, p, post) || !crate::engine::mana::can_pay_tapping(g, p, &[src], 6, "") {
        return Ok(vec![]);
    }
    let gy = g.player(p).gy.clone();
    let Some(c) = best_rebel(g, p, 5, Some(&gy)) else { return Ok(vec![]) };
    let u = fetch_u(g, p, rebel_value(g, p, c));
    Ok(vec![ability(u, format!("Ramosian Revivalist: return {}", g.db.get(c).name), src, revivalist_go, c.0 as i64)])
}

fn revivalist_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !searcher_ok(g, p, src) || !can_pay(g, p, 6, "", false) || !g.player(p).gy.contains(&c) {
        return Ok(false); // (the target must be in the graveyard to activate)
    }
    if !crate::engine::reserve::pay_tapping(g, p, &[src], 6, "")? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    crate::glog!(g, "  {} activates Ramosian Revivalist, targeting {}", pname(g, p), g.db.get(c).name);
    if ability_window(g, p, Some(src), &format!("return {} to the battlefield", g.db.get(c).name), None, None)? {
        // the target was fixed on activation: if it left the graveyard meanwhile, the ability does nothing
        if remove_first(&mut g.player_mut(p).gy, c) {
            crate::glog!(g, "    Ramosian Revivalist puts {} onto the battlefield", g.db.get(c).name);
            g.player_mut(p).stat("rebels_fetched", 1);
            enter(g, p, c, Enter::default())?;
        } else {
            crate::glog!(g, "    Ramosian Revivalist's target is gone: nothing happens");
        }
    }
    Ok(true)
}

// ================================================================== creatures with abilities
/// galadriel._opp_creatures
fn opp_creatures(g: &Game, p: PlayerId, pred: impl Fn(PermId) -> bool) -> Vec<PermId> {
    g.opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| g.is_creature(m) && !g.perm(m).phased && !untargetable(g, m) && pred(m))
        .collect()
}

/// Lawbringer / Lightbringer: {T}, sacrifice it: exile target red / black creature (the AI on a threat, or an
/// attacker)
fn bringer_opts(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !searcher_ok(g, p, src) || post == Some(false) {
        return Ok(vec![]);
    }
    let colour = if name_of(g, src) == "Lawbringer" { 'R' } else { 'B' };
    let w = Colors::from_letters("W");
    let tg = opp_creatures(g, p, |m| colors_of(g, m).has(colour) && !protected_from(g, m, w));
    let Some(t) = max_by(&tg, |m| pval(g, m)) else { return Ok(vec![]) };
    if pval(g, t) < 3.0 {
        return Ok(vec![]);
    }
    let label = format!("{}: exile {}", name_of(g, src), name_of(g, t));
    Ok(vec![ability(0.8 + 0.5 * pval(g, t), label, src, bringer_go, t.0 as i64)])
}

fn bringer_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    bringer_use(g, p, src, PermId(arg as u32))
}

/// galadriel.bringer_use
pub fn bringer_use(g: &mut Game, p: PlayerId, src: PermId, t: PermId) -> Res<bool> {
    if !controls(g, p, src) || g.perm(src).tapped || !on_bf(g, t) {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    let sname = name_of(g, src);
    crate::glog!(g, "  {} sacrifices {}: exile {}", pname(g, p), sname, name_of(g, t));
    die(g, src, "sac")?;
    let cd = g.perm(src).cd.unwrap();
    let colour = if name_of(g, src) == "Lawbringer" { 'R' } else { 'B' };
    let mut t = t;
    if ability_window_card(
        g,
        p,
        cd,
        &format!("exile {}", name_of(g, t)),
        Some(6.0),
        crate::engine::stack::aim(&mut t, move |g: &Game, n| {
            g.is_creature(n) && crate::engine::values::colors_of(g, n).has(colour)
        }),
    )? && on_bf(g, t)
        && !untargetable(g, t)
    {
        apply_removal(g, Some(p), t, "exile", None)?;
    }
    Ok(true)
}

/// galadriel.tapper_target: an opposing creature this tapper can tap that would block your best attacker
fn tapper_target(g: &Game, p: PlayerId, src: PermId) -> Option<PermId> {
    let tough = if name_of(g, src) == "Errant Doomsayers" { 2 } else { 99 };
    guildmage_target(g, p).filter(|&t| etgh(g, t) <= tough)
}

/// galadriel.TAPPERS: (generic, pips)
fn tapper_cost(name: &str) -> Option<(u32, &'static str)> {
    match name {
        "Errant Doomsayers" => Some((0, "")),
        "Whipcorder" => Some((0, "W")),
        _ => None,
    }
}

/// Errant Doomsayers ({T}: tap target creature with toughness 2 or less) and Whipcorder ({W}, {T}: tap target
/// creature), before your combat: the creature that would block your attacker. Whipcorder's morph is practice mode.
fn tapper_opts(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let Some((gen_, pips)) = tapper_cost(name_of(g, src)) else { return Ok(vec![]) };
    if !searcher_ok(g, p, src) || post != Some(false) || g.active != Some(p) || !can_pay(g, p, gen_, pips, false) {
        return Ok(vec![]);
    }
    let Some(t) = tapper_target(g, p, src) else { return Ok(vec![]) };
    let label = format!("{}: tap {}", name_of(g, src), name_of(g, t));
    Ok(vec![ability(1.0 + 0.5 * pval(g, t), label, src, tapper_go, t.0 as i64)])
}

fn tapper_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let Some((gen_, pips)) = tapper_cost(name_of(g, src)) else { return Ok(false) };
    tapper_use(g, p, src, PermId(arg as u32), gen_, pips)
}

/// galadriel.tapper_use
fn tapper_use(g: &mut Game, p: PlayerId, src: PermId, t: PermId, gen_: u32, pips: &str) -> Res<bool> {
    if !searcher_ok(g, p, src)
        || !on_bf(g, t)
        || g.perm(t).tapped
        || !crate::engine::mana::can_pay_tapping(g, p, &[src], gen_, pips)
    {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_tapping(g, p, &[src], gen_, pips)? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    crate::glog!(g, "  {} activates {}: tap {}", pname(g, p), name_of(g, src), name_of(g, t));
    let most = if name_of(g, src) == "Errant Doomsayers" { 2 } else { i32::MAX };
    let mut t = t;
    if ability_window(
        g,
        p,
        Some(src),
        &format!("tap {}", name_of(g, t)),
        None,
        crate::engine::stack::aim(&mut t, move |g: &Game, n| {
            g.is_creature(n) && (most == i32::MAX || crate::engine::values::etgh(g, n) <= most)
        }),
    )? && on_bf(g, t)
        && crate::engine::ward::pay_ward(g, p, t)?
    {
        g.perm_mut(t).tapped = true;
    }
    Ok(true)
}

// --- generic-paths (2026-11-01): the answers to an attack and the taps before another player's combat, for any
// deck holding the cards. They were the galadriel deck's hand AI (`brain::attack_response`, `stack::step_priority`),
// deleted with it, which left these cards no way to be used on another player's turn
// (`documents/audit/phase4/generic-paths-2026-11-01.md`).

/// Errant Doomsayers and Whipcorder, before another player's combat (q is not the active player): tap the creature
/// of the active player that would attack hardest (power 3 or more, able to attack now; Doomsayers: toughness 2 or
/// less). Each tapper is used once, if its cost can be paid.
pub fn precombat(g: &mut Game, q: PlayerId) -> Res {
    let Some(a) = g.active else { return Ok(()) };
    if a == q {
        return Ok(());
    }
    let tappers: Vec<PermId> = g
        .player(q)
        .perms
        .iter()
        .copied()
        .filter(|&m| card_name(g, m).is_some_and(|n| tapper_cost(n).is_some()))
        .collect();
    for src in tappers {
        let name = name_of(g, src);
        let (gen_, pips) = tapper_cost(name).unwrap();
        if !searcher_ok(g, q, src) || !crate::engine::mana::can_pay_tapping(g, q, &[src], gen_, pips) {
            continue;
        }
        let tough = if name == "Errant Doomsayers" { 2 } else { 99 };
        let cands: Vec<PermId> = g
            .player(a)
            .perms
            .iter()
            .copied()
            .filter(|&m| {
                let x = g.perm(m);
                g.is_creature(m)
                    && !x.tapped
                    && !x.phased
                    && !untargetable(g, m)
                    && etgh(g, m) <= tough
                    && epow(g, m) >= 3
                    && (!x.sick || crate::engine::combat::has_haste(g, m))
            })
            .collect();
        let Some(t) = max_by(&cands, |m| epow(g, m) as f64) else { continue };
        tapper_use(g, q, src, t, gen_, pips)?;
    }
    Ok(())
}

/// an answer to an attack from one of d's permanents
#[derive(Debug, Clone, Copy)]
pub enum Answer {
    /// Ballista Squad: X damage to an attacker (X its toughness)
    Ballista { src: PermId, a: PermId, x: u32 },
    /// Lawbringer / Lightbringer: exile a red / black attacker
    Bringer { src: PermId, a: PermId },
}

/// d is attacked by p with `atk`: the answers d's permanents give (Ballista Squad kills an attacker it can pay the X
/// for; Lawbringer and Lightbringer exile a red or black one), each with its worth (the attacker's value and power)
pub fn attack_answers(g: &Game, d: PlayerId, p: PlayerId, atk: &[PermId]) -> Vec<(f64, Answer)> {
    let mut out = vec![];
    let w = Colors::from_letters("W");
    for &src in &g.player(d).perms {
        if g.perm(src).cd.is_none() || !searcher_ok(g, d, src) {
            continue;
        }
        let n = name_of(g, src);
        if n == "Ballista Squad" {
            let have = total_mana(g, d, false) as i32 - 1;
            for &a in atk {
                if !controls(g, p, a) || untargetable(g, a) || protected_from(g, a, w) || repl::no_damage(g, a) {
                    continue;
                }
                let x = etgh(g, a);
                // {T} is part of the cost: the Squad is no mana for it
                if x > have
                    || crate::engine::values::indestructible(g, a)
                    || !crate::engine::mana::can_pay_tapping(g, d, &[src], x.max(0) as u32, "W")
                {
                    continue;
                }
                let v = pval(g, a) + 0.3 * epow(g, a) as f64 - 0.4 * x as f64;
                out.push((v, Answer::Ballista { src, a, x: x.max(0) as u32 }));
            }
        } else if n == "Lawbringer" || n == "Lightbringer" {
            let col = if n == "Lawbringer" { 'R' } else { 'B' };
            for &a in atk {
                if controls(g, p, a) && colors_of(g, a).has(col) && !untargetable(g, a) && !protected_from(g, a, w) {
                    out.push((pval(g, a) + 0.3 * epow(g, a) as f64 - 1.0, Answer::Bringer { src, a }));
                }
            }
        }
    }
    out
}

/// use answer `a` (d's): true if it was used
pub fn answer(g: &mut Game, d: PlayerId, a: Answer) -> Res<bool> {
    match a {
        Answer::Ballista { src, a, x } => ballista_use(g, d, src, a, x),
        Answer::Bringer { src, a } => bringer_use(g, d, src, a),
    }
}

/// Ballista Squad: {X}{W}, {T}: X damage to target attacking or blocking creature
fn ballista_use(g: &mut Game, p: PlayerId, src: PermId, t: PermId, x: u32) -> Res<bool> {
    if !searcher_ok(g, p, src) || !on_bf(g, t) || !can_pay(g, p, x, "W", false) {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_tapping(g, p, &[src], x, "W")? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    crate::glog!(g, "  {} activates Ballista Squad: {x} damage to {}", pname(g, p), name_of(g, t));
    let mut t = t;
    if ability_window(
        g,
        p,
        Some(src),
        &format!("{x} damage to {}", name_of(g, t)),
        Some(5.0),
        crate::engine::stack::aim(&mut t, crate::engine::stack::rule::combatant),
    )? && on_bf(g, t)
        && !repl::no_damage(g, t)
        && etgh(g, t) <= x as i32
    {
        crate::engine::life::removal_damage(g, p, Some(src), t, x as i32, None)?;
    }
    Ok(true)
}

/// galadriel.vanguard_blocks (CI.vanguard_blocks): after combat damage, each Defiant Vanguard that blocked destroys
/// itself and the attacker
pub fn vanguard_blocks(g: &mut Game, assign: &[(PermId, PermId)]) -> Res {
    for &(a, b) in assign {
        if card_name(g, b) != Some("Defiant Vanguard") {
            continue;
        }
        let bo = g.perm(b).owner;
        if !trigger_window(g, bo, Some(b), &format!("destroy it and {}", name_of(g, a)), Some(5.0))? {
            continue;
        }
        if on_bf(g, a) {
            die(g, a, "destroy")?;
        }
        if on_bf(g, b) {
            die(g, b, "destroy")?;
        }
    }
    Ok(())
}

/// Knight of the Holy Nimbus (CI.SELF_REGEN): flanking; if it would be destroyed it regenerates, unless an opponent
/// paid {2} this turn (the AI pays when it can; a person decides whether to pay).
fn nimbus_regen(g: &mut Game, m: PermId) -> Res<bool> {
    let p = g.perm(m).owner;
    let st = g.turn_stamp();
    if g.perm(m).data.get(DataKey::Noregen) == Some(&Val::Stamp(st)) {
        return Ok(false);
    }
    let order: Vec<PlayerId> = match g.active {
        Some(a) => std::iter::once(a).chain(g.after(a)).collect(),
        None => g.opps(p).collect(),
    };
    for q in order {
        if q == p || !g.player(q).alive {
            continue;
        }
        if human_of(g, q).is_some() {
            if choices::pay_tax(g, q, 2, "Knight of the Holy Nimbus (it can't regenerate this turn)")? {
                g.perm_mut(m).data.set(DataKey::Noregen, Val::Stamp(st));
                return Ok(false);
            }
        } else if can_pay(g, q, 2, "", false) && pval(g, m) >= 1.5 && pay(g, q, 2, "", false)?.ok() {
            crate::glog!(g, "    {} pays {{2}}: Knight of the Holy Nimbus can't regenerate", pname(g, q));
            g.perm_mut(m).data.set(DataKey::Noregen, Val::Stamp(st));
            return Ok(false);
        }
    }
    crate::engine::zones::regenerated(g, m);
    add_kw(g, m, "regenerated");
    crate::glog!(g, "    Knight of the Holy Nimbus regenerates");
    Ok(true)
}

// ================================================================== Mangara, Tocasia's Welcome, Voice of Resurgence
/// Mangara, the Diplomat: draws when an opponent attacks you with two or more creatures ...
fn mangara_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], d: PlayerId) -> Res<Vec<PermId>> {
    let o = g.perm(src).owner;
    if p == o || d != o || atk.len() < 2 {
        return Ok(vec![]);
    }
    if trigger_window(g, o, Some(src), "draw a card", None)? {
        draw(g, o, 1, false)?;
    }
    Ok(vec![])
}

/// ... and when an opponent casts their second spell each turn
fn mangara_cast(g: &mut Game, src: Src, caster: PlayerId, _c: CardId) -> Res {
    let o = g.perm(src).owner;
    if caster == o || g.player(caster).spells_this_turn != 2 {
        return Ok(());
    }
    if trigger_window(g, o, Some(src), "draw a card", None)? {
        draw(g, o, 1, false)?;
    }
    Ok(())
}

/// Tocasia's Welcome: once each turn, when one or more creatures with mana value 3 or less enter under your control,
/// draw a card
fn tocasia(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if g.perm(m).owner != o || !g.is_creature(m) || (g.perm(m).cd.is_some() && crate::engine::values::mv_of(g, m) > 3) {
        return Ok(());
    }
    let k = intern(&format!("tocasia{}", src.0));
    if g.player(o).flag_turn.get(k) == Some(&g.turn_stamp()) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "draw a card", None)? {
        return Ok(());
    }
    if once_per_turn(g, o, k) {
        draw(g, o, 1, false)?;
    }
    Ok(())
}

/// galadriel._voice_token: an Elemental whose size is the number of creatures you control
fn voice_token(g: &mut Game, p: PlayerId) -> Res {
    g.selfpt = true;
    let spec =
        Tokens { tgh: Some(1), color: Some(Colors::from_letters("GW")), types: vec!["elemental"], ..Tokens::new(1, 1) };
    for x in make_tokens(g, p, spec)? {
        g.perm_mut(x).data.set(DataKey::Voice, Val::Bool(true));
    }
    crate::glog!(g, "    {} creates an Elemental (its size is the number of creatures they control)", pname(g, p));
    Ok(())
}

/// galadriel.voice_pt (common.TOKEN_PT): the Elemental's power and toughness are the number of creatures you control
fn voice_pt(g: &Game, m: PermId) -> (i32, i32) {
    if !g.perm(m).data.truthy(DataKey::Voice) {
        return (0, 0);
    }
    let o = g.perm(m).owner;
    let n = g.player(o).perms.iter().filter(|&&x| g.is_creature(x) && !g.perm(x).phased).count() as i32;
    (n - 1, n - 1)
}

/// Voice of Resurgence: an Elemental token when an opponent casts a spell during your turn ...
fn voice_cast(g: &mut Game, src: Src, caster: PlayerId, _c: CardId) -> Res {
    let o = g.perm(src).owner;
    if caster == o || g.active != Some(o) {
        return Ok(());
    }
    if trigger_window(g, o, Some(src), "an Elemental token", None)? {
        voice_token(g, o)?;
    }
    Ok(())
}

/// ... and when it dies
fn voice_dies(g: &mut Game, _src: Src, m: PermId, _cause: Sym) -> Res {
    let o = g.perm(m).owner;
    if trigger_window(g, o, Some(m), "an Elemental token", None)? {
        voice_token(g, o)?;
    }
    Ok(())
}

// ================================================================== Crackdown
/// galadriel.crackdown_on (CI.crackdown_on): Crackdown is on the battlefield
pub fn crackdown_on(g: &Game) -> bool {
    g.players
        .iter()
        .filter(|q| q.alive)
        .any(|q| q.perms.iter().any(|&m| !g.perm(m).phased && card_name(g, m) == Some("Crackdown")))
}

/// galadriel.crackdown_holds (CI.crackdown_holds): a nonwhite creature with power 3 or greater doesn't untap
pub fn crackdown_holds(g: &Game, m: PermId) -> bool {
    g.is_creature(m) && !colors_of(g, m).has('W') && epow(g, m) >= 3
}

// ================================================================== Abduction
/// Abduction: enchant creature: you control it; it untaps as the Aura enters; when it dies, it returns to its owner.
/// A person picks the creature.
fn abduction(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let t = if human_of(g, p).is_some() {
        cards::pick_creature(g, p, "Abduction: enchant (and gain control of) which creature?", false, false, None)?
    } else {
        best_steal(g, p, g.perm(src).cd)
    };
    let Some(t) = t else {
        leave(g, src)?;
        to_zone_card(g, src, Zone::Gy);
        return Ok(());
    };
    if g.perm(t).owner == p {
        g.perm_mut(src).attached = Some(t);
        return abduction_untap(g, p, src, t);
    }
    let cd = g.perm(src).cd;
    let to = g.perm(t).owner;
    if protect_response(g, to, t, "steal", Some(p), cd)? || !on_bf(g, t) {
        leave(g, src)?;
        to_zone_card(g, src, Zone::Gy);
        return Ok(());
    }
    steal(g, p, t, false)?;
    g.perm_mut(src).attached = Some(t);
    abduction_untap(g, p, src, t)
}

/// galadriel._abduction_untap
fn abduction_untap(g: &mut Game, p: PlayerId, src: PermId, t: PermId) -> Res {
    g.perm_mut(src).data.set(DataKey::Abducted, Val::Perm(t)); // remembered: the creature is detached as it dies
    // "When this Aura enters, untap enchanted creature" is a triggered ability; gaining control is not
    for _ in 0..crate::engine::hooks::enters_trigger_times(g, p, Some(src), Some(src)) {
        if trigger_window(g, p, Some(src), &format!("untap {}", name_of(g, t)), None)? && controls(g, p, t) {
            g.perm_mut(t).tapped = false;
        }
    }
    Ok(())
}

/// the enchanted creature died: that card returns to the battlefield under its owner's control
fn abduction_dies(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if g.perm(src).data.get(DataKey::Abducted) != Some(&Val::Perm(m)) {
        return Ok(());
    }
    let owner = g.perm(m).orig;
    let Some(cd) = g.perm(m).cd else { return Ok(()) };
    if g.perm(m).token || !g.player(owner).alive {
        return Ok(());
    }
    let so = g.perm(src).owner;
    let text = format!("{} returns to {}", name_of(g, m), pname(g, owner));
    if !trigger_window(g, so, Some(src), &text, None)? {
        return Ok(());
    }
    if remove_first(&mut g.player_mut(owner).gy, cd) {
        enter(g, owner, cd, Enter::default())?;
        crate::glog!(
            g,
            "    {} returns to the battlefield under {}'s control (Abduction)",
            name_of(g, m),
            pname(g, owner)
        );
    }
    Ok(())
}

/// Abduction leaves: control of the creature returns
fn abduction_leaves(g: &mut Game, src: Src, _m: PermId) -> Res {
    let so = g.perm(src).owner;
    let Some(h) = g.perm(src).attached else { return Ok(()) };
    let orig = g.perm(h).orig;
    if controls(g, so, h) && orig != so && g.player(orig).alive {
        crate::engine::control::note_phase_holder(g, h, so);
        g.player_mut(so).perms.retain(|&x| x != h);
        g.perm_mut(h).owner = orig;
        g.player_mut(orig).perms.push(h);
        g.bf_ver += 1;
    }
    Ok(())
}

/// Abduction falls off when its creature is gone
fn abduction_sba(g: &mut Game, src: Src) -> Res {
    if !on_bf(g, src) {
        return Ok(());
    }
    let gone = g.perm(src).attached.is_none_or(|a| !on_bf(g, a));
    if gone {
        g.perm_mut(src).attached = None;
        leave(g, src)?;
        to_zone_card(g, src, Zone::Gy);
    }
    Ok(())
}

// ================================================================== spells
/// Bribery: the best creature in an opponent's library onto the battlefield under your control (a person chooses
/// the opponent and the card).
fn bribery(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    if g.opps(p).next().is_none() {
        return Ok("gy");
    }
    let (q, pick) = if human_of(g, p).is_some() {
        let opps = crate::engine::values::target_opponents(g, p, crate::cards::Colors::from_letters("U"));
        if opps.is_empty() {
            return Ok("gy");
        }
        let q = match ctx.face {
            Some(q) => q,
            None => cards::pick_player(g, p, "target", "Bribery: search which opponent's library?", &opps)?,
        };
        let mut cs: Vec<CardId> =
            crate::engine::zones::searchable_in(g, p, q).into_iter().filter(|&x| g.db.get(x).creature).collect();
        cs.sort_by(|&a, &b| {
            let (da, db) = (g.db.get(a), g.db.get(b));
            db.cmc.cmp(&da.cmc).then_with(|| da.name.cmp(&db.name))
        });
        let mut pick = None;
        if !cs.is_empty() {
            let labels: Vec<String> =
                cs.iter().map(|&x| format!("{} (mana value {})", g.db.get(x).name, g.db.get(x).cmc)).collect();
            let prompt = format!(
                "Bribery: put which creature from {}'s library onto the battlefield under your control?",
                pname(g, q)
            );
            pick = choices::choose(g, p, "search", &prompt, &labels, Some("find nothing"), None)?.map(|j| cs[j]);
        }
        (Some(q), pick)
    } else {
        match ctx.face {
            Some(q) => (Some(q), bribery_from(g, p, q).map(|x| x.0)),
            None => bribery_pick(g, p),
        }
    };
    let Some(q) = q else { return Ok("gy") };
    if let Some(x) = pick {
        remove_first(&mut g.player_mut(q).library, x);
        crate::glog!(g, "    Bribery: {} takes {} from {}'s library", pname(g, p), g.db.get(x).name, pname(g, q));
    }
    crate::engine::tutors::shuffle_only(g, q); // p searched q's library, q did not
    if let Some(x) = pick {
        enter(g, p, x, Enter { orig: Some(q), ..Enter::default() })?;
    }
    Ok("gy")
}

/// galadriel.bribery_pick: (the opponent, the creature card): bomb rating twice, mana value, and 3 for a flier
pub fn bribery_pick(g: &Game, p: PlayerId) -> (Option<PlayerId>, Option<CardId>) {
    let mut best: (Option<PlayerId>, Option<CardId>, f64) = (None, None, -1.0);
    let opps = crate::engine::values::target_opponents(g, p, crate::cards::Colors::from_letters("U"));
    for &q in &opps {
        if let Some((x, v)) = bribery_from(g, p, q)
            && v > best.2
        {
            best = (Some(q), Some(x), v);
        }
    }
    (best.0.or_else(|| opps.first().copied()), best.1)
}

/// the best creature card in q's library for Bribery, and its rating
fn bribery_from(g: &Game, p: PlayerId, q: PlayerId) -> Option<(CardId, f64)> {
    let mut best: Option<(CardId, f64)> = None;
    for x in crate::engine::zones::searchable_in(g, p, q) {
        let d = g.db.get(x);
        if d.creature {
            let v = (d.bomb * 2) as f64 + d.cmc as f64 + if d.tag(Tag::Fly) { 3.0 } else { 0.0 };
            if best.is_none_or(|b| v > b.1) {
                best = Some((x, v));
            }
        }
    }
    best
}

/// galadriel.eot_returns (CI.eot_returns): the beginning of the end step: creatures exiled by Eerie Interlude return
/// under their owner's control
pub fn eot_returns(g: &mut Game) -> Res {
    if g.eot_returns.is_empty() {
        return Ok(());
    }
    let rs = std::mem::take(&mut g.eot_returns);
    for (p, cd) in rs {
        // also cards waiting in the graveyard (Ghoulish Impetus returns itself from there)
        if !g.player(p).alive {
            continue;
        }
        if g.player(p).exile.contains(&cd) {
            g.player_mut(p).exile.take(cd);
        } else if g.player(p).gy.contains(&cd) {
            remove_first(&mut g.player_mut(p).gy, cd);
        } else {
            continue;
        }
        let n = enter(g, p, cd, Enter::default())?;
        g.perm_mut(n).is_cmd = cd == g.player(p).cmd;
        crate::glog!(g, "    {} returns to the battlefield (Eerie Interlude)", g.db.get(cd).name);
    }
    Ok(())
}

/// galadriel.interlude: exile your creatures ms; they return at the beginning of the next end step (tokens are gone
/// for good)
pub fn interlude(g: &mut Game, p: PlayerId, ms: &[PermId]) -> Res {
    // the creatures are exiled at the same time: one batch of its own (never the wipe's it may be cast in response to),
    // and the triggers wait until all have left (Syr Vondam sees the others leave with him)
    g.batch += 1;
    let prev_batch = g.cur_batch.replace(g.batch);
    g.resolving += 1;
    let back = interlude_exile(g, p, ms);
    g.resolving -= 1;
    g.cur_batch = prev_batch;
    let back = back?;
    // (each comes back under its owner's control, `eot_returns`)
    g.eot_returns.extend(back.iter().copied());
    let names: Vec<&str> = back.iter().map(|&(_, c)| &*g.db.get(c).name).collect();
    crate::glog!(
        g,
        "    Eerie Interlude exiles {} until the end step",
        if names.is_empty() { "nothing".to_string() } else { names.join(", ") }
    );
    if g.resolving == 0 && !g.trig_queue.is_empty() && !g.over {
        crate::engine::stack::flush_triggers(g)?;
    }
    Ok(())
}

/// (owner, card) of the creatures of p's in ms that Eerie Interlude exiled (tokens are gone for good)
fn interlude_exile(g: &mut Game, p: PlayerId, ms: &[PermId]) -> Res<Vec<(PlayerId, CardId)>> {
    let mut back = vec![];
    for &m in ms {
        if !controls(g, p, m) {
            continue;
        }
        let (cd, owner, tok) = (g.perm(m).cd, g.perm(m).orig, g.perm(m).token);
        leave(g, m)?;
        if !tok && let Some(cd) = cd {
            g.player_mut(owner).exile.push(cd);
            back.push((owner, cd));
        }
        crate::engine::zones::exiled_from_bf(g, m, None)?; // (a token is exiled too, and does not come back)
    }
    Ok(back)
}

/// the AI's targets as it casts Eerie Interlude: its creatures with something to do again (`impls::slotted`)
pub(crate) fn eerie_picks(
    g: &Game,
    p: PlayerId,
    _c: CardId,
    _ctx: &Ctx,
) -> (Vec<usize>, Vec<crate::impls::slotted::Pick>) {
    let mine = g.player(p).perms.iter().copied();
    let mine = mine.filter(|&m| g.is_creature(m) && !g.perm(m).phased && !g.perm(m).token && etb_worth(g, p, m) > 0.0);
    (vec![], mine.map(|m| (Some(m), None)).collect())
}

/// Eerie Interlude: exile any number of target creatures you control; they return at the beginning of the next end step
fn eerie(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let ms: Vec<PermId> = ctx.slots.iter().filter_map(|x| x.0).filter(|&m| controls(g, p, m)).collect();
    interlude(g, p, &ms)?;
    Ok("gy")
}

/// galadriel.etb_worth: what blinking creature m gains: its enters effect, and Galadriel's Alliance
pub fn etb_worth(g: &Game, p: PlayerId, m: PermId) -> f64 {
    let mut v = 0.0;
    let Some(cd) = g.perm(m).cd else { return v };
    v += crate::ai::card_etb_value(g, p, cd);
    if named(g, p, "Galadriel, Light of Valinor").is_some() && &*g.db.get(cd).name != "Galadriel, Light of Valinor" {
        v += 1.5;
    }
    v
}

/// Flicker: exiles a nontoken permanent and returns it at once under its owner's control (the AI blinks its best
/// enters-the-battlefield creature; a person picks).
fn flicker(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let t = match ctx.target {
        Some(t) => Some(t),
        None if human_of(g, p).is_some() => {
            let cands: Vec<PermId> = g
                .players
                .iter()
                .filter(|q| q.alive)
                .flat_map(|q| q.perms.iter().copied())
                .filter(|&m| {
                    let x = g.perm(m);
                    !x.token && !x.phased && x.cd.is_some() && !(x.owner != p && untargetable(g, m))
                })
                .collect();
            if cands.is_empty() {
                return Ok("gy");
            }
            cards::pick_perm(g, p, "target", "Flicker: exile and return which nontoken permanent?", &cands, None)?
        }
        None => flicker_target(g, p),
    };
    let Some(t) = t.filter(|&t| on_bf(g, t)) else { return Ok("gy") };
    let Some(cd) = g.perm(t).cd else { return Ok("gy") };
    let owner = g.perm(t).orig;
    leave(g, t)?;
    let n = enter(g, owner, cd, Enter::default())?;
    g.perm_mut(n).is_cmd = cd == g.player(owner).cmd;
    crate::engine::zones::exiled_from_bf(g, t, Some(n))?;
    crate::glog!(g, "    Flicker: {} leaves and returns", g.db.get(cd).name);
    Ok("gy")
}

/// galadriel.flicker_target
pub fn flicker_target(g: &Game, p: PlayerId) -> Option<PermId> {
    let mine: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            !x.token && g.is_creature(m) && !x.phased && x.cd.is_some()
        })
        .collect();
    max_by(&mine, |m| etb_worth(g, p, m))
}

/// Planar Genesis: top four: a land onto the battlefield tapped, or else a card into your hand; the rest to the bottom
/// in a random order (a person picks).
fn genesis(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let n = 4.min(g.player(p).library.len());
    let mut top = vec![];
    for _ in 0..n {
        top.push(g.player_mut(p).library.pop().unwrap());
    }
    let lands: Vec<CardId> = top.iter().copied().filter(|&x| g.db.get(x).land).collect();
    let (mut land, mut take) = (None, None);
    if human_of(g, p).is_some() {
        if !lands.is_empty() {
            let names: Vec<String> = top.iter().map(|&x| g.db.get(x).name.to_string()).collect();
            let labels: Vec<String> = lands.iter().map(|&x| g.db.get(x).name.to_string()).collect();
            let prompt =
                format!("Planar Genesis: put a land onto the battlefield tapped? (top four: {})", names.join(", "));
            land = choices::choose(g, p, "choose", &prompt, &labels, Some("no land"), None)?.map(|k| lands[k]);
        }
        if land.is_none() && !top.is_empty() {
            let labels: Vec<String> = top.iter().map(|&x| g.db.get(x).name.to_string()).collect();
            let k = choices::choose_one(g, p, "choose", "Planar Genesis: put which card into your hand?", &labels)?;
            take = Some(top[k]);
        }
    } else if !lands.is_empty() && g.player(p).lands.len() < 8 {
        land = Some(lands[0]);
    } else {
        take = max_by(&top, |x| card_worth(g, p, x, false));
    }
    // `x is not land`: the card objects are shared, so every copy of the chosen card is left out (as in the Python)
    let mut rest: Vec<CardId> = top.iter().copied().filter(|&x| Some(x) != land && Some(x) != take).collect();
    g.rng.shuffle(&mut rest);
    for x in rest {
        g.player_mut(p).library.insert(0, x);
    }
    if let Some(l) = land {
        // not the land drop: onto the battlefield tapped
        crate::glog!(g, "    Planar Genesis: {} puts {} onto the battlefield tapped", pname(g, p), g.db.get(l).name);
        // (its "When this land enters" trigger runs too)
        let how = crate::engine::turn::PutIn::TAPPED;
        crate::engine::turn::land_put_in(g, p, l, how)?;
    }
    if let Some(t) = take {
        g.player_mut(p).hand.push(t);
        g.player_mut(p).seen.insert(t);
        crate::glog!(g, "    Planar Genesis: {} takes a card", pname(g, p));
    }
    Ok("gy")
}

/// Planar Genesis: at an opponent's end step
fn genesis_eot(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some()
        || g.active == Some(p)
        || !g.player(p).hand.contains(&c)
        || !crate::engine::mana::can_pay_cast(g, p, c, 0, "GU")
    {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 2.2,
        label: "Planar Genesis".into(),
        act: Some(Action::Plan { f: genesis_go, arg: c.0 as i64 }),
    }])
}

fn genesis_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !crate::engine::mana::can_pay_cast(g, p, c, 0, "GU") {
        return Ok(false);
    }
    if !crate::engine::mana::pay_cast(g, p, c, 0, "GU")?.checked() {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx::default())?; // (it takes the card from the hand and counts it)
    Ok(true)
}

pub(crate) const RETURN_TO_DUST: &str = "Return to Dust";

/// what a target of Return to Dust must be: an artifact or enchantment p may target
fn dust_ok(g: &Game, p: PlayerId, c: CardId, m: PermId) -> bool {
    let ty = crate::engine::values::ptypes(g, m);
    on_bf(g, m)
        && !g.perm(m).phased
        && (ty.has(Types::ARTIFACT) || ty.has(Types::ENCHANTMENT))
        && crate::engine::values::may_target(g, p, g.db.get(c).colors, m)
}

/// Return to Dust cast in your main phase: "up to one other target", chosen as it is cast (CR 601.2c)
pub(crate) fn dust_second(g: &Game, p: PlayerId, c: CardId, ctx: &mut Ctx) -> Res {
    let Some(t) = ctx.target else { return Ok(()) };
    if !ctx.perms.is_empty() || g.active != Some(p) || !in_main(g) {
        return Ok(());
    }
    let cands: Vec<PermId> = g
        .players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().chain(q.lands.iter().filter(|l| !q.perms.contains(l))).copied())
        .filter(|&m| m != t && dust_ok(g, p, c, m))
        .collect();
    let second = if human_of(g, p).is_some() {
        if cands.is_empty() {
            return Ok(());
        }
        cards::pick_perm(
            g,
            p,
            "target",
            "Return to Dust (main phase): exile up to one other artifact or enchantment?",
            &cands,
            Some("no second target"),
        )?
    } else {
        // the best opposing one worth it whose ward can be paid
        let mut theirs: Vec<PermId> =
            cands.into_iter().filter(|&m| g.perm(m).owner != p && pval(g, m) >= 1.0).collect();
        theirs.sort_by(|&a, &b| pval(g, b).total_cmp(&pval(g, a)));
        crate::engine::ward::pick_n(g, p, &theirs, 1).first().copied()
    };
    ctx.perms.extend(second);
    Ok(())
}

/// Return to Dust: exile its targets, those that are still legal
fn dust(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let targets: Vec<PermId> =
        ctx.target.into_iter().chain(ctx.perms.iter().copied()).filter(|&t| dust_ok(g, p, c, t)).collect();
    // every ward is settled before the first exile: an unpaid one counters all of it
    crate::engine::damage::with_targets(g, p, &targets, |g| {
        for &t in &targets {
            apply_removal(g, Some(p), t, "exile", Some(c))?;
        }
        Ok(())
    })?;
    Ok("gy")
}

/// Unbreakable Formation: your creatures gain indestructible; cast in your main phase, also a +1/+1 counter and
/// vigilance
fn formation_spell(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let addendum = g.active == Some(p) && in_main(g);
    formation(g, p, addendum);
    Ok("gy")
}

/// galadriel.formation
pub fn formation(g: &mut Game, p: PlayerId, addendum: bool) {
    for m in g.player(p).perms.clone() {
        if g.is_creature(m) && !g.perm(m).phased {
            add_kw(g, m, "indestructible");
            if addendum {
                repl::put_plus(g, m, 1);
                add_kw(g, m, "vigilance");
            }
        }
    }
    crate::glog!(
        g,
        "    {}'s creatures gain indestructible{}",
        pname(g, p),
        if addendum { ", a +1/+1 counter and vigilance" } else { "" }
    );
}

// ================================================================== mana
/// galadriel._elves: the Elf creatures p controls
fn elves(g: &Game, p: PlayerId) -> u32 {
    g.player(p).perms.iter().filter(|&&m| g.is_creature(m) && !g.perm(m).phased && has_type(g, m, "elf")).count() as u32
}

/// Elvish Archdruid: other Elves you control get +1/+1; {T}: {G} for each Elf you control (replaces t1's count,
/// which counted every Elf permanent)
fn archdruid_mana(g: &Game, p: PlayerId, _m: PermId) -> u32 {
    elves(g, p)
}

/// galadriel._drum_creatures
fn drum_creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).tapped && !g.perm(m).phased).collect()
}

/// Springleaf Drum: {T}, tap an untapped creature you control: one mana of any colour
fn drum_mana(g: &Game, p: PlayerId, _m: PermId) -> u32 {
    !drum_creatures(g, p).is_empty() as u32
}

/// galadriel._drum_tap: tap an untapped creature you control as part of the cost: the AI taps one that won't attack (a person
/// chooses).
fn drum_tap(g: &mut Game, p: PlayerId, _m: PermId, _used: u32) -> Res {
    let cs = drum_creatures(g, p);
    if human_of(g, p).is_some() && cs.len() > 1 {
        let x = cards::pick_perm(g, p, "choose", "Springleaf Drum: tap which creature?", &cs, None)?;
        if let Some(x) = x {
            g.perm_mut(x).tapped = true;
        }
        return Ok(());
    }
    if let Some(x) = first_min(&cs, |x| {
        let y = g.perm(x);
        (!y.sick, !y.noatk, epow(g, x))
    }) {
        g.perm_mut(x).tapped = true;
    }
    Ok(())
}

// ================================================================== the AI: cast priorities
// ================================================================== the AI: protection and wipes
// ============================================================= Mirror Entity, Whipcorder's morph, Elspeth's emblem
/// galadriel.mirror: Mirror Entity: until end of turn your creatures have base power and toughness X/X and every
/// creature type (practice mode's activation, play/cards.py: phase 9 calls it)
pub fn mirror(g: &mut Game, p: PlayerId, x: i32) -> Res {
    let mine = g.player(p).perms.clone();
    for &m in &mine {
        if !g.is_creature(m) || g.perm(m).phased {
            continue;
        }
        let (pw, tg) = (g.perm(m).pow, g.perm(m).tgh);
        let e = &mut g.perm_mut(m).eot_pt;
        *e = (e.0 + x - pw, e.1 + x - tg);
        add_kw(g, m, "all types");
    }
    crate::glog!(g, "    {}'s creatures are {x}/{x} until end of turn", pname(g, p));
    crate::engine::life::die_without_toughness(g, &mine)
}

/// galadriel.enter_face_down: morph: a face-down 2/2 creature with no name and no abilities (Whipcorder); turned face
/// up for its morph cost (practice mode, phase 9)
pub fn enter_face_down(g: &mut Game, p: PlayerId, c: CardId) -> Res<PermId> {
    let m = enter(g, p, c, Enter { was_cast: true, ..Enter::default() })?;
    make_blank(g, m, None);
    crate::glog!(g, "    {} has a face-down 2/2 creature", pname(g, p));
    Ok(m)
}

/// the third element of `DataKey::Facedown`: a copy of a face-down permanent (not face down itself), and a face-down
/// permanent an effect has since turned into something else with no abilities (it stays that when turned face up)
const BLANK_COPY: &str = "copy";
const TRANSFORMED: &str = "transformed";

/// m takes a face-down permanent's characteristics (CR 708.2): a 2/2 creature with no name, types, colours or
/// abilities; its own power and toughness are kept for when it is turned face up. `copy`: it only copies one
pub fn make_blank(g: &mut Game, m: PermId, copy: Option<()>) {
    let x = g.perm_mut(m);
    let mut kept = vec![Val::Int(x.pow as i64), Val::Int(x.tgh as i64)];
    if copy.is_some() {
        kept.push(Val::Str(BLANK_COPY));
        (x.fly, x.dt, x.vig, x.lifelink) = (false, false, false, false);
    }
    x.data.set(DataKey::Facedown, Val::List(kept));
    (x.pow, x.tgh) = (2, 2);
    x.neutered = true;
}

/// is x face down (a copy of a face-down permanent is not: nothing turns it up, and it has no disguise ward)
pub fn face_down(x: &crate::state::Perm) -> bool {
    x.data.truthy(DataKey::Facedown)
        && !matches!(x.data.get(DataKey::Facedown), Some(Val::List(v)) if v.get(2) == Some(&Val::Str(BLANK_COPY)))
}

/// an effect made the face-down m something else with no abilities, with the power and toughness it has now
pub fn transformed_face_down(g: &mut Game, m: PermId) {
    let x = g.perm_mut(m);
    if x.data.truthy(DataKey::Facedown) {
        let kept = vec![Val::Int(x.pow as i64), Val::Int(x.tgh as i64), Val::Str(TRANSFORMED)];
        x.data.set(DataKey::Facedown, Val::List(kept));
    }
}

/// galadriel.turn_face_up (practice mode, phase 9)
pub fn turn_face_up(g: &mut Game, p: PlayerId, m: PermId) {
    let x = g.perm(m);
    let (pw, tg, blank) = match x.data.get(DataKey::Facedown) {
        Some(Val::List(v)) if v.len() >= 2 => {
            (v[0].int() as i32, v[1].int() as i32, v.get(2) == Some(&Val::Str(TRANSFORMED)))
        }
        _ => (x.pow, x.tgh, false),
    };
    // under an Aura that sets its base power and toughness, the printed ones are what the Aura gives back; an Oko's
    // stay for good
    if g.perm(m).lost_for_good == 0 && !crate::impls::rules::printed_under_aura(g, m, pw, tg) {
        (g.perm_mut(m).pow, g.perm_mut(m).tgh) = (pw, tg);
    }
    g.perm_mut(m).data.remove(DataKey::Facedown);
    crate::engine::chars::abilities_return(g, m, m);
    if blank {
        g.perm_mut(m).neutered = true; // (a transformed face with no abilities keeps none)
    }

    crate::glog!(g, "  {} turns {} face up", pname(g, p), name_of(g, m));
}

/// galadriel.elspeth_emblem (CI.elspeth_emblem): creatures p controls get +2/+2 and have flying
pub fn elspeth_emblem(g: &mut Game, p: PlayerId) {
    g.player_mut(p).elspeth_emblem = true;
    g.dsl_on = true; // flying is read through the keyword checks
    crate::glog!(g, "    {} gets an emblem: creatures they control get +2/+2 and have flying", pname(g, p));
}

// ================================================================== other modules' functions this one uses
// These port functions of modules other agents port in phase 6. Replace them with those modules' functions (same
// names) once they land.

pub use super::marchesa::{best_steal, steal};
pub use super::zur::guildmage_target;

pub use super::t2::blink;

/// t2.blink_value, as a float for this module's sums
pub fn blink_value(g: &Game, p: PlayerId, m: PermId) -> f64 {
    super::t2::blink_value(g, p, m) as f64
}

// ================================================================== registry
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    for n in ["Kindred Discovery", "Door of Destinies", "Patchwork Banner", "Vanquisher's Banner"] {
        r.card(db, n)?.as_enters = Some(name_type);
    }
    r.creature_pt.push(typed_pt);
    r.card(db, "Door of Destinies")?.cast = Some(door);
    let c = r.card(db, "Patchwork Banner")?;
    c.etb = Some(live); // registers the card (its +1/+1 lives in typed_pt)
    at_once(c, Event::Etb, true);
    r.card(db, "Vanquisher's Banner")?.cast = Some(vanquisher);
    let c = r.card(db, "Secluded Courtyard")?;
    c.land_cols = Some(courtyard_cols);
    c.land_etb = Some(courtyard_etb);
    c.etb = Some(live);
    at_once(c, Event::Etb, true);
    r.card(db, "Maskwood Nexus")?.options = Some(maskwood_ai);
    r.card(db, "Galadriel, Light of Valinor")?.etb = Some(alliance);
    r.card(db, "Panharmonicon")?.trigger_copies = Some(panharmonicon);
    for (n, _, _) in SEARCHERS {
        r.card(db, n)?.options = Some(searcher_opts);
    }
    r.card(db, LIN)?.options = Some(lin);
    r.card(db, "Ramosian Revivalist")?.options = Some(revivalist);
    for n in ["Lawbringer", "Lightbringer"] {
        r.card(db, n)?.options = Some(bringer_opts);
    }
    for n in ["Errant Doomsayers", "Whipcorder"] {
        r.card(db, n)?.options = Some(tapper_opts);
    }
    r.card(db, "Knight of the Holy Nimbus")?.self_regen = Some(nimbus_regen);
    let c = r.card(db, "Mangara, the Diplomat")?;
    c.attack = Some(mangara_attack);
    c.cast = Some(mangara_cast);
    let c = r.card(db, "Tocasia's Welcome")?;
    c.etb = Some(tocasia);
    c.tokens_enter = Some(crate::engine::hooks::queue_etb_per_token);
    *c = c.enter_queues(Event::TokensEnter);
    r.token_pt.push(voice_pt);
    let c = r.card(db, "Voice of Resurgence")?;
    c.cast = Some(voice_cast);
    c.self_dies = Some(voice_dies);
    let c = r.card(db, "Crackdown")?;
    c.etb = Some(live);
    at_once(c, Event::Etb, true);
    let c = r.card(db, "Abduction")?;
    c.etb = Some(abduction); // no trigger_window of its own: at once
    at_once(c, Event::Etb, true);
    // mixed: it takes control as it enters (setup, runs now); `abduction_untap` is the trigger part
    c.dies = Some(abduction_dies);
    c.leaves = Some(abduction_leaves);
    at_once(c, Event::Leaves, true);
    c.sba = Some(abduction_sba);
    r.card(db, "Bribery")?.resolve = Some(bribery);
    r.card(db, "Eerie Interlude")?.resolve = Some(eerie);
    r.card(db, "Flicker")?.resolve = Some(flicker);
    let c = r.card(db, "Planar Genesis")?;
    c.resolve = Some(genesis);
    c.hand_options = Some(genesis_eot);
    r.card(db, "Return to Dust")?.resolve = Some(dust);
    r.card(db, "Unbreakable Formation")?.resolve = Some(formation_spell);
    let c = r.card(db, "Elvish Archdruid")?;
    c.etb = Some(live);
    at_once(c, Event::Etb, true);
    c.dyn_mana_perm = Some(archdruid_mana);
    let c = r.card(db, "Springleaf Drum")?;
    c.etb = Some(live);
    at_once(c, Event::Etb, true);
    c.dyn_mana_perm = Some(drum_mana);
    c.on_tap_perm = Some(drum_tap);
    Ok(())
}
