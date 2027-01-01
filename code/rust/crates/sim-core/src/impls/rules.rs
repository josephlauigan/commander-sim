//! Python's `cards/impl/rules.py`: rules the pool cards were approximating, made exact (mana sources, counter
//! interactions, removal restrictions and taxes, "becomes a 3/3" effects, Council's Judgment's vote, Fact or Fiction's
//! split, ability locks, emblems, planeswalker ultimates, and single-card clauses).
//!
//! The ultimates rules.py appends to other modules' walkers are `WalkerAb` constants here: t3.rs's walkers list
//! theirs; the walkers of common.py (Teferi, Hero of Dominaria), t4.py (Chandra, Torch of Defiance; Kaito Shizuki)
//! and t5.py (Tezzeret the Seeker; Jace, Wielder of Mysteries) end their lists with `TEFERI_ULT`, `CHANDRA_ULT`,
//! `KAITO_ULT`, `TEZZ_ULT` and `JWOM_ULT` once those modules are ported.

use super::common::WalkerAb;
use super::partials::{
    at_once, best_opp_creature, best_opp_nonland, eot_kw, first_max, first_min, name_of, of_type, on, pack,
    remove_card, unpack,
};
use super::t3::{card_is, controls, eot, live_creatures, sort_desc};
use crate::cards::{CardDb, Colors, Types};
use crate::engine::cast::castable;
use crate::engine::cast::discard_worst;
use crate::engine::life::{check_state, gain, lose_life};
use crate::engine::mana::{can_pay, can_pay_price, pay, pay_price, restr_ok};
use crate::engine::pool::Restr;
use crate::engine::removal::apply_removal;
use crate::engine::stack::cast_window;
use crate::engine::stack::trigger_window;
use crate::engine::tutors::shuffle_only;
use crate::engine::tutors::{card_worth, shuffle_library};
use crate::engine::values::{artifact_perms, colors_of, epow, equipped, etgh, has_type, pval, shielded, threat};
use crate::engine::zones::take_found;
use crate::engine::zones::{
    Enter, Tokens, Zone, add_treasure, die, discard_cards, draw, enter, exile_perm, leave, make_tokens, max_by, min_by,
    searchable, to_zone_card,
};
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt, Registry, Src};
use crate::human::{choices, human_of};
use crate::ids::{CardId, PermId, PlayerId};
use crate::pysum::PySum;
use crate::state::{Ctx, DataKey, Game, Val};
use crate::sym::Sym;
use crate::tag::Tag;

fn pname(g: &Game, p: PlayerId) -> Sym {
    g.player(p).name
}

// ================================================================== mana sources
/// the sources whose tap takes another permanent with it (Springleaf Drum's own hooks are in galadriel.rs)
pub(crate) const SECOND_TAP_SOURCES: [&str; 3] = ["Springleaf Drum", "Jaspera Sentinel", "Gene Pollinator"];

/// Springleaf Drum, Jaspera Sentinel: mana only while another untapped creature can be tapped
fn drum(g: &Game, p: PlayerId, m: PermId) -> u32 {
    g.player(p).perms.iter().any(|&x| x != m && g.is_creature(x) && !g.perm(x).tapped && !g.perm(x).phased) as u32
}

/// tap the least useful untapped creature (a summoning-sick one first)
fn drum_tap(g: &mut Game, p: PlayerId, _m: PermId, _used: u32) -> Res {
    let cs: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&x| g.is_creature(x) && !g.perm(x).tapped && !g.perm(x).phased)
        .collect();
    if let Some(x) = first_min(&cs, |x| (!g.perm(x).sick, pval(g, x))) {
        g.perm_mut(x).tapped = true;
    }
    Ok(())
}

/// Lotus Petal: sacrificed as it's tapped for mana
pub fn petal_sac(g: &mut Game, p: PlayerId, m: PermId, _used: u32) -> Res {
    if on(g, p, m) {
        leave(g, m)?;
        to_zone_card(g, m, Zone::Gy);
    }
    Ok(())
}

/// rules.halfling_colors: Delighted Halfling's coloured mana only pays for legendary spells (None: colourless)
pub fn halfling_colors(g: &Game, p: PlayerId) -> Option<Colors> {
    restr_ok(g, p, Restr::Legendary).then_some(Colors::ALL)
}

/// rules.dryad_colors: Dryad of the Ilysian Grove: p's lands tap for any colour in its identity
pub fn dryad_colors(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| !g.perm(m).phased && name_of(g, m) == "Dryad of the Ilysian Grove")
}

// ================================================================== tax payments
/// rules.REPLACED_TAG_ENGINES: engines whose card code replaces the generic 'eng' upkeep draw; Seymour Flux: impls/sheoldred.rs
pub fn replaced_tag_engine(name: &str) -> bool {
    matches!(name, "Mystic Remora" | "Sylvan Library" | "Seymour Flux")
}

// ================================================================== counters
/// your decks' keys (engine.CTHRESH): they never answer with Veil of Summer
const CTHRESH: [&str; 6] = ["seph", "yshtola", "najeela", "omnath", "sheoldred", "cloud"];

/// Veil of Summer, the AI's answer: q's spell is the target of a counterspell (stack item `top_id`, on the stack
/// already, its caster has paid): q casts Veil of Summer in response, whatever the counterspell is (blue, black, a red
/// blast, colourless). Once Veil resolves the counterspell does nothing (`stack::resolve_counter_with`), and so does
/// every later one this turn. Your decks never answer this way (`CTHRESH`); a person casts their own Veil.
pub fn veil_respond(g: &mut Game, q: PlayerId, top_id: u32) -> Res<bool> {
    if crate::human::is_human(g, q) || CTHRESH.contains(&g.player(q).key) {
        return Ok(false);
    }
    let Some(target) = g.stack.iter().find(|x| x.id == top_id).and_then(|x| x.ctx.counter.or(x.ctx.aim)) else {
        return Ok(false);
    };
    let Some(spell) = g.stack.iter().find(|x| x.id == target).cloned() else { return Ok(false) };
    if spell.controller != q || spell.countered || !crate::engine::stack::counterable(g, &spell) {
        return Ok(false);
    }
    // only for a spell that matters (JD, 2026-11-06): a combo piece, the commander, or a spell the engine rates as
    // important (`imp` 6 or more, the commander's level); a minor spell is let go and the Veil kept for the line
    if !veil_worth(g, q, &spell) {
        return Ok(false);
    }
    let Some(v) = g.player(q).hand.iter().copied().find(|&c| &*g.db.get(c).name == VEIL) else {
        return Ok(false);
    };
    let cost = crate::engine::mana::cost_of(g, q, v);
    if !castable(g, q, v, "hand") || !can_pay_price(g, q, v, &cost, false) {
        return Ok(false);
    }
    let pay = |h: &mut Game| {
        let paid = pay_price(h, q, v, &cost, false)?.ok();
        if paid {
            crate::glog!(h, "    {} responds with Veil of Summer", pname(h, q));
        }
        Ok(paid)
    };
    Ok(crate::engine::cast::cast_held(g, q, v, "hand", "hand", Ctx::default(), pay)?.was_cast())
}

pub const VEIL: &str = "Veil of Summer";

/// is q's spell worth a Veil of Summer: a modelled combo piece, q's commander, or a spell rated at the commander's
/// importance or more (`engine::cast::CMD_IMP`)
pub fn veil_worth(g: &Game, q: PlayerId, spell: &crate::state::StackItem) -> bool {
    let Some(c) = spell.card else { return false };
    crate::cardcode::is_combo_piece(g, c) || g.player(q).is_commander(c) || spell.imp >= crate::engine::cast::CMD_IMP
}

/// Veil of Summer resolves: "Draw a card if an opponent has cast a blue or black spell this turn. Spells you control
/// can't be countered this turn. You and permanents you control gain hexproof from blue and from black until end of
/// turn." The permanents are the ones there are as it resolves (a permanent that enters later this turn has none).
fn veil_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let st = g.turn_stamp();
    let blue_or_black = g.players.iter().filter(|x| x.id != p).any(|x| match &x.turn_casts {
        Some((s, cs)) if *s == st => cs.iter().any(|&c| {
            let k = g.db.get(c).colors;
            k.has('U') || k.has('B')
        }),
        _ => false,
    });
    if blue_or_black {
        draw(g, p, 1, false)?;
    }
    g.player_mut(p).veil_turn = Some(st);
    let mut mine: Vec<PermId> = g.player(p).perms.iter().chain(g.player(p).lands.iter()).copied().collect();
    mine.retain(|&m| g.perm(m).on_bf);
    for m in mine {
        eot_kw(g, m, "hx_U");
        eot_kw(g, m, "hx_B");
    }
    crate::glog!(
        g,
        "    Veil of Summer: {}'s spells can't be countered this turn, hexproof from blue and black{}",
        pname(g, p),
        if blue_or_black { " (an opponent cast a blue or black spell: draws a card)" } else { "" }
    );
    Ok("gy")
}

// ================================================================== removal restrictions and taxes
/// rules.removal_taxes: targeting costs: Terror of the Peaks (3 life); damage to Phyrexian Obliterator costs
/// permanents. False would stop the removal (nothing here does).
pub fn removal_taxes(g: &mut Game, actor: Option<PlayerId>, m: PermId, kind: Sym) -> Res<bool> {
    let name = name_of(g, m).to_string();
    let Some(a) = actor else { return Ok(true) };
    if name == "Terror of the Peaks" {
        lose_life(g, a, 3, Some(a), "other", None)?;
    }
    if name == "Phyrexian Obliterator" && kind.starts_with("dmg") {
        let n: i32 = kind[3..].parse().unwrap_or(0);
        for _ in 0..n {
            let ps: Vec<PermId> = g.player(a).perms.iter().copied().filter(|&x| !g.perm(x).phased).collect();
            if let Some(x) = min_by(&ps, |x| pval(g, x)) {
                die(g, x, "sac")?;
            }
        }
    }
    Ok(true)
}

/// rules.transform_away: 'becomes a 3/3 Elk' (Kenrith's Transformation, Oko), 'becomes a 0/1 indestructible Insect'
/// (Darksteel Mutation), 'becomes a Forest' (Song of the Dryads)
pub fn transform_away(g: &mut Game, m: PermId, kind: Sym) -> Res {
    if !g.perm(m).on_bf {
        return Ok(());
    }
    if kind == "forest" || kind == "moon" {
        // --- Tiers 4/5 (heliod-zur): "moon": a colourless land with "{T}: Add {C}" (Imprisoned in the Moon), a Wastes
        let land = if kind == "moon" { "Wastes" } else { "Forest" };
        let (o, tapped) = (g.perm(m).owner, g.perm(m).tapped);
        leave(g, m)?;
        let forest = g.db.id(land).expect("Forest and Wastes are in the card database");
        crate::engine::turn::land_in_place(g, o, forest, tapped);
        crate::glog!(g, "    {} becomes a {}", g.perm(m).name, land);
        return Ok(());
    }
    // the Aura that does it, when one does: it keeps what it takes away (`transform_detach` gives it back)
    let aura = g.rem_src.filter(|&a| g.perm(a).on_bf && is_type_aura(g, a, kind));
    let before = transform_state(g, m);
    crate::engine::chars::remove_abilities(g, m);
    if aura.is_none() {
        g.perm_mut(m).lost_for_good = g.perm(m).loss_time;
    }
    let x = g.perm_mut(m);
    // its creature types go (types added from here on are kept on top of the new one); card types stay listed
    x.ttypes.retain(|t| matches!(*t, "artifact" | "enchantment" | "land"));
    if kind == "elk" {
        (x.pow, x.tgh) = (3, 3);
        x.data.set(DataKey::Elk, Val::Bool(true));
    } else if kind == "coward" {
        (x.pow, x.tgh) = (0, 1); // --- Tiers 1/2 (lightpaws): Reprobation, a 0/1 Coward (not indestructible)
    } else {
        (x.pow, x.tgh) = (0, 1);
        x.data.set(DataKey::Indestr, Val::Bool(true));
    }
    let only = match kind {
        "elk" => "elk",
        "coward" => "coward",
        _ => "insect",
    };
    x.data.set(DataKey::NewType, Val::Str(only)); // it loses its other creature types
    (x.fly, x.dt, x.lifelink) = (false, false, false);
    if kind == "mutate" {
        x.plus = x.plus.min(0);
    }
    crate::impls::galadriel::transformed_face_down(g, m);
    g.bf_ver += 1;
    let lost_plus = before.plus - g.perm(m).plus;
    match aura {
        Some(a) => {
            g.perm_mut(a).data.set(DataKey::Held, TransformState { plus: lost_plus, ..before }.val());
            crate::impls::zur::lock_attach(g, a, m)?;
        }
        None => {
            // a change for good (Oko): an Aura leaving later does not undo it
            let now = TransformState { plus: 0, ..transform_state(g, m) }.val();
            let base = held_base(&now, 3);
            for a in g.auras.clone() {
                if g.perm(a).attached != Some(m) {
                    continue;
                }
                if is_type_aura(g, a, "") {
                    // Darksteel Mutation's indestructibility goes with it: what it holds says what was there before
                    let mut now = now.clone();
                    if let (Val::List(v), Some(Val::List(old))) = (&mut now, g.perm(a).data.get(DataKey::Held)) {
                        v[HELD_INDESTR] = old[HELD_INDESTR].clone();
                    }
                    g.perm_mut(a).data.set(DataKey::Held, now);
                } else if removes_abilities(g, a) {
                    set_held_base(g, a, &base);
                }
            }
        }
    }
    crate::glog!(
        g,
        "    {} becomes a {} with no abilities",
        g.perm(m).name,
        match &*kind {
            "elk" => "3/3 Elk",
            "coward" => "0/1 Coward",
            _ => "0/1 Insect",
        }
    );
    Ok(())
}

/// an Aura under which what it enchants has no abilities: the type-changing ones, and Kasmina's Transmutation
pub(crate) fn removes_abilities(g: &Game, a: PermId) -> bool {
    is_type_aura(g, a, "") || g.perm(a).cd.is_some_and(|c| &*g.db.get(c).name == "Kasmina's Transmutation")
}

/// m turns face up under such an Aura: the Aura keeps the card's printed power, toughness and keywords, to give back
/// when it leaves (the first one attached holds them: a later one hands over to it). False if there is no such Aura
pub(crate) fn printed_under_aura(g: &mut Game, m: PermId, pow: i32, tgh: i32) -> bool {
    let Some(a) =
        g.auras.iter().copied().find(|&a| g.perm(a).on_bf && g.perm(a).attached == Some(m) && removes_abilities(g, a))
    else {
        return false;
    };
    let x = g.perm(m);
    let flags = x.cd.map_or([x.fly, x.dt, x.vig, x.lifelink], |c| {
        let t = &g.db.get(c).tags;
        [Tag::Fly, Tag::Dt, Tag::Vig, Tag::Lifelink].map(|k| t.has(k))
    });
    set_held_base(g, a, &Base { pow, tgh, flags });
    true
}

/// base power and toughness and the four keywords (flying, deathtouch, vigilance, lifelink): what every Aura of
/// `removes_abilities` replaces and holds
struct Base {
    pow: i32,
    tgh: i32,
    flags: [bool; 4],
}

/// where `Indestr` is in what a type-changing Aura holds (`TransformState::val`)
const HELD_INDESTR: usize = 8;

/// where the keyword flags begin in what Aura `a` holds (`TransformState::val`; `bulk_blue::kasmina_attach`)
fn flags_at(g: &Game, a: PermId) -> usize {
    if is_type_aura(g, a, "") { 3 } else { 2 }
}

fn held_base(held: &Val, at: usize) -> Base {
    let Val::List(v) = held else { return Base { pow: 0, tgh: 0, flags: [false; 4] } };
    let int = |i: usize| if let Some(Val::Int(n)) = v.get(i) { *n as i32 } else { 0 };
    let flag = |i: usize| matches!(v.get(i), Some(Val::Bool(true)));
    Base { pow: int(0), tgh: int(1), flags: [flag(at), flag(at + 1), flag(at + 2), flag(at + 3)] }
}

fn set_held_base(g: &mut Game, a: PermId, base: &Base) {
    let at = flags_at(g, a);
    if let Some(Val::List(v)) = g.perm_mut(a).data.get_mut(DataKey::Held) {
        (v[0], v[1]) = (Val::Int(base.pow as i64), Val::Int(base.tgh as i64));
        for (i, f) in base.flags.into_iter().enumerate() {
            v[at + i] = Val::Bool(f);
        }
    }
}

/// the first Aura attached after `a` to `host` that passes `like`: it takes over what `a` held
fn later_aura(g: &Game, a: PermId, host: PermId, like: impl Fn(&Game, PermId) -> bool) -> Option<PermId> {
    let at = g.auras.iter().position(|&b| b == a).map_or(g.auras.len(), |i| i + 1);
    g.auras[at..].iter().copied().find(|&b| g.perm(b).attached == Some(host) && like(g, b))
}

/// an Aura `a` that sets base power and toughness leaves `host`: where a later one still holds the creature, that one
/// takes over what `a` held (and its own setting stays); else it comes back
pub(crate) fn hand_over_base(g: &mut Game, a: PermId, host: PermId, held: &Val) {
    let base = held_base(held, flags_at(g, a));
    match later_aura(g, a, host, removes_abilities) {
        Some(b) => set_held_base(g, b, &base),
        None => {
            let x = g.perm_mut(host);
            (x.pow, x.tgh) = (base.pow, base.tgh);
            [x.fly, x.dt, x.vig, x.lifelink] = base.flags;
        }
    }
}

/// an Aura that changes the types of what it enchants (`rem=elk`, `mutate`, `coward`); `kind` "" is any of them
fn is_type_aura(g: &Game, a: PermId, kind: &str) -> bool {
    g.perm(a).cd.is_some_and(|c| {
        let d = g.db.get(c);
        d.types.has(Types::ENCHANTMENT)
            && d.tags
                .str(Tag::Rem)
                .is_some_and(|r| matches!(r, "elk" | "mutate" | "coward") && (kind.is_empty() || r == kind))
    })
}

/// what a type-changing effect replaces on a permanent; `plus` is the +1/+1 counters it removed
struct TransformState {
    pow: i32,
    tgh: i32,
    flags: [bool; 7],
    new_type: Val,
    plus: i32,
    ttypes: Vec<Sym>,
}

fn transform_state(g: &Game, m: PermId) -> TransformState {
    let x = g.perm(m);
    TransformState {
        pow: x.pow,
        tgh: x.tgh,
        flags: [
            x.fly,
            x.dt,
            x.vig,
            x.lifelink,
            x.neutered,
            x.data.truthy(DataKey::Indestr),
            x.data.truthy(DataKey::Elk),
        ],
        new_type: x.data.get(DataKey::NewType).cloned().unwrap_or(Val::None),
        plus: x.plus,
        ttypes: x.ttypes.clone(),
    }
}

impl TransformState {
    fn val(&self) -> Val {
        let mut v = vec![Val::Int(self.pow as i64), Val::Int(self.tgh as i64), Val::Int(self.plus as i64)];
        v.extend(self.flags.iter().map(|&b| Val::Bool(b)));
        v.push(self.new_type.clone());
        v.extend(self.ttypes.iter().map(|&t| Val::Str(t)));
        Val::List(v)
    }
}

/// the type-changing Aura `a` left the battlefield: what it took away comes back. Where a later one still holds the
/// permanent, that one takes over what this one kept: base power, toughness and keywords go to the next Aura that sets
/// them (Kasmina's Transmutation too), the types to the next type-changing one
pub fn transform_detach(g: &mut Game, a: PermId) {
    if !is_type_aura(g, a, "") {
        return;
    }
    let Some(held @ Val::List(_)) = g.perm(a).data.get(DataKey::Held).cloned() else { return };
    g.perm_mut(a).data.set(DataKey::Held, Val::None);
    let Some(host) = g.perm(a).attached.filter(|&h| g.perm(h).on_bf) else { return };
    let Val::List(v) = &held else { return };
    hand_over_base(g, a, host, &held);
    let flag = |i: usize| matches!(v.get(i), Some(Val::Bool(true)));
    // Darksteel Mutation's indestructibility ends with it, whatever types a later Aura still sets
    if is_type_aura(g, a, "mutate")
        && !flag(HELD_INDESTR)
        && !g.auras.iter().any(|&b| b != a && g.perm(b).attached == Some(host) && is_type_aura(g, b, "mutate"))
    {
        g.perm_mut(host).data.remove(DataKey::Indestr);
        for b in g.auras.clone() {
            if b != a
                && g.perm(b).attached == Some(host)
                && is_type_aura(g, b, "")
                && let Some(Val::List(w)) = g.perm_mut(b).data.get_mut(DataKey::Held)
            {
                w[HELD_INDESTR] = Val::Bool(false);
            }
        }
    }
    if let Some(b) = later_aura(g, a, host, |g, b| is_type_aura(g, b, "")) {
        // its types were taken after `a`'s: it gives back what `a` found. Its own base stays as handed over above
        let base = g.perm(b).data.get(DataKey::Held).map(|h| held_base(h, flags_at(g, b)));
        g.perm_mut(b).data.set(DataKey::Held, held.clone());
        if let Some(base) = base {
            set_held_base(g, b, &base);
        }
    } else {
        let int = |i: usize| if let Some(Val::Int(n)) = v.get(i) { *n as i32 } else { 0 };
        let x = g.perm_mut(host);
        x.plus += int(2);
        x.neutered = flag(7);
        for (key, on) in [(DataKey::Indestr, flag(HELD_INDESTR)), (DataKey::Elk, flag(9))] {
            if on {
                x.data.set(key, Val::Bool(true));
            } else {
                x.data.remove(key);
            }
        }
        match v.get(10) {
            Some(Val::Str(t)) => x.data.set(DataKey::NewType, Val::Str(t)),
            _ => {
                x.data.remove(DataKey::NewType);
            }
        }
        for t in v.iter().skip(11) {
            if let Val::Str(t) = t
                && !x.ttypes.contains(t)
            {
                x.ttypes.push(t);
            }
        }
        crate::engine::chars::abilities_return(g, host, a);
        crate::glog!(g, "    {} is itself again", g.perm(host).name);
        return;
    }
    crate::engine::chars::abilities_return(g, host, a);
}

// ================================================================== Council's Judgment: the vote
/// cast when the best opposing nonland permanent is worth exiling
fn judgment_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    match best_opp_nonland(g, p, |_, _| true) {
        Some(t) if pval(g, t) >= 4.0 => 58,
        _ => 0,
    }
}

/// how much voter `v` wants `m` (controlled by `c`) exiled: another player's permanent by its value, more so the
/// more threatening its controller is; v's own permanent never beats another player's (it is minus its value)
fn judgment_score(g: &Game, v: PlayerId, (m, c): (PermId, PlayerId)) -> f64 {
    if c == v { -pval(g, m) - 1.0 } else { pval(g, m) * (1.0 + 0.3 * threat(g, v, c)) }
}

/// will of the council: each player votes for a nonland permanent the caster doesn't control (their own included for
/// everyone but the caster); every permanent with the most votes, or tied for the most, is exiled
fn judgment(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let mut votes: Vec<(PermId, u32)> = vec![];
    let voters: Vec<PlayerId> = g.players.iter().filter(|q| q.alive).map(|q| q.id).collect();
    for &v in &voters {
        if crate::human::is_human(g, v) {
            // practice mode: the person casts their own vote: any nonland permanent the caster doesn't control
            let cands: Vec<PermId> = voters
                .iter()
                .filter(|&&q| q != p)
                .flat_map(|&q| g.player(q).perms.iter().copied())
                .filter(|&m| !g.perm(m).phased)
                .collect();
            if cands.is_empty() {
                continue;
            }
            let pick = crate::human::cards::pick_perm(
                g,
                v,
                "choose",
                &format!("Council's Judgment: vote for a nonland permanent {} doesn't control", pname(g, p)),
                &cands,
                None,
            )?
            .unwrap_or(cands[0]);
            match votes.iter_mut().find(|x| x.0 == pick) {
                Some(x) => x.1 += 1,
                None => votes.push((pick, 1)),
            }
            continue;
        }
        // an AI voter: any nonland permanent the caster doesn't control, its own included (Oracle). It votes for the one
        // it most wants gone (another player's board, weighted by how threatening that player is); one of its own only
        // when nothing else is legal (every own permanent scores below every other player's)
        let cands: Vec<(PermId, PlayerId)> = voters
            .iter()
            .filter(|&&q| q != p)
            .flat_map(|&q| g.player(q).perms.iter().map(move |&m| (m, q)))
            .filter(|&(m, _)| !g.perm(m).phased)
            .collect();
        let Some(&(pick, _)) =
            cands.iter().max_by(|a, b| judgment_score(g, v, **a).total_cmp(&judgment_score(g, v, **b)))
        else {
            continue;
        };
        crate::glog!(g, "    {} votes for {}", pname(g, v), g.perm(pick).name);
        match votes.iter_mut().find(|x| x.0 == pick) {
            Some(x) => x.1 += 1,
            None => votes.push((pick, 1)),
        }
    }
    let Some(top) = votes.iter().map(|x| x.1).max() else { return Ok("gy") };
    for (m, n) in votes {
        if n == top && g.perm(m).on_bf {
            crate::glog!(g, "    Council's Judgment exiles {} ({} votes)", g.perm(m).name, n);
            exile_perm(g, m)?;
        }
    }
    Ok("gy")
}

// ================================================================== Fact or Fiction: the split
fn fof_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    45
}

/// the most threatened opponent splits the five into the piles that leave you least; you take the better pile
fn fof(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let mut top = vec![];
    for _ in 0..g.player(p).library.len().min(5) {
        top.push(g.player_mut(p).library.pop().unwrap());
    }
    if top.is_empty() {
        return Ok("gy");
    }
    let gy0 = g.player(p).gy.len(); // --- gycast: the pile that goes to the graveyard arrives together
    let human_splitter = g.opps(p).find(|&q| g.player(q).alive && crate::human::is_human(g, q));
    if let Some(q) = human_splitter.filter(|_| !crate::human::is_human(g, p)) {
        // the person is the opponent who splits: they divide the five, the AI takes the better pile
        let names =
            |g: &Game, cs: &[CardId]| cs.iter().map(|&c| g.db.get(c).name.to_string()).collect::<Vec<_>>().join(", ");
        let mut left = top.clone();
        let mut pile_a: Vec<CardId> = vec![];
        let shown = names(g, &top);
        while !left.is_empty() {
            let labels: Vec<String> = left.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
            let prompt = format!(
                "Fact or Fiction ({}): split these five into two piles ({}). Pick the cards for pile 1, then done (pile 1 now: {})",
                g.player(p).name,
                shown,
                if pile_a.is_empty() { "empty".to_string() } else { names(g, &pile_a) }
            );
            match crate::human::choices::choose(g, q, "choose", &prompt, &labels, Some("done"), None)? {
                Some(k) => pile_a.push(left.remove(k)),
                None => break,
            }
        }
        let pile_b = left;
        crate::glog!(
            g,
            "    {} splits Fact or Fiction: [{}] and [{}]",
            g.player(q).name,
            names(g, &pile_a),
            names(g, &pile_b)
        );
        let wa: f64 = pile_a.iter().map(|&x| card_worth(g, p, x, false).max(0.0)).psum();
        let wb: f64 = pile_b.iter().map(|&x| card_worth(g, p, x, false).max(0.0)).psum();
        let take_a = wa >= wb;
        for x in pile_a.iter().chain(pile_b.iter()).copied().collect::<Vec<_>>() {
            let pl = g.player_mut(p);
            if pile_a.contains(&x) == take_a {
                pl.hand.push(x);
                pl.seen.insert(x);
            } else {
                pl.gy.push(x);
            }
        }
        fof_order(g, p, gy0)?;
        return Ok("gy");
    }
    let w: Vec<f64> = top.iter().map(|&x| card_worth(g, p, x, false).max(0.0)).collect();
    let all = w.iter().copied().psum();
    let mut best: Option<(f64, usize, bool)> = None;
    for mask in 0..(1usize << top.len()) {
        let a = (0..top.len()).filter(|i| mask >> i & 1 == 1).map(|i| w[i]).psum();
        let b = all - a;
        if best.is_none_or(|x| a.max(b) < x.0) {
            best = Some((a.max(b), mask, a >= b));
        }
    }
    let (_, mask, take_a) = best.unwrap();
    if crate::human::is_human(g, p) {
        // an opponent (the AI) splits as above; the person takes one of the two piles
        let names =
            |g: &Game, cs: &[CardId]| cs.iter().map(|&c| g.db.get(c).name.to_string()).collect::<Vec<_>>().join(", ");
        let pile_a: Vec<CardId> = (0..top.len()).filter(|&i| mask >> i & 1 == 1).map(|i| top[i]).collect();
        let pile_b: Vec<CardId> = (0..top.len()).filter(|&i| mask >> i & 1 == 0).map(|i| top[i]).collect();
        let labels = vec![format!("pile 1: {}", names(g, &pile_a)), format!("pile 2: {}", names(g, &pile_b))];
        let k = crate::human::choices::choose_one(
            g,
            p,
            "choose",
            "Fact or Fiction: an opponent split the five cards into two piles. Take one pile into your hand (the other goes to the graveyard)",
            &labels,
        )?;
        let pile = if k == 0 { pile_a } else { pile_b };
        for x in top {
            let pl = g.player_mut(p);
            if pile.contains(&x) {
                pl.hand.push(x);
                pl.seen.insert(x);
            } else {
                pl.gy.push(x);
            }
        }
        fof_order(g, p, gy0)?;
        return Ok("gy");
    }
    let pile: Vec<CardId> = (0..top.len()).filter(|&i| (mask >> i & 1 == 1) == take_a).map(|i| top[i]).collect();
    for x in top {
        let pl = g.player_mut(p);
        if pile.contains(&x) {
            pl.hand.push(x);
            pl.seen.insert(x);
        } else {
            pl.gy.push(x);
        }
    }
    fof_order(g, p, gy0)?;
    Ok("gy")
}

/// --- gycast: the cards Fact or Fiction put into the graveyard (from index `from` on) arrived together: their owner orders them
fn fof_order(g: &mut Game, p: PlayerId, from: usize) -> Res {
    let batch: Vec<CardId> = g.player(p).gy[from..].to_vec();
    crate::engine::gycast::order_batch(g, p, &batch)
}

// ================================================================== Boros Charm
/// 4 damage to a player at 4 life or less (the indestructible mode is the protection AI's)
fn boros_charm(g: &mut Game, c: CardId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if !crate::engine::mana::can_pay_cast(g, p, c, 0, "RW") || !castable(g, p, c, "hand") {
        return Ok(vec![]);
    }
    let lethal = crate::engine::choice::target_opps(g, p)
        .into_iter()
        .find(|&q| crate::engine::life::damage_kills(g, Some(p), None, q, 4) && !shielded(g, q));
    let Some(q) = lethal else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: 9.0,
        label: "Boros Charm (4 damage, lethal)".into(),
        act: Some(Action::Plan { f: boros_go, arg: pack(c.0 as u32, q.0 as u32) }),
    }])
}

fn boros_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, q) = unpack(arg);
    let (c, q) = (CardId(c as u16), PlayerId(q as u8));
    if !g.player(p).hand.contains(&c) || !crate::engine::mana::can_pay_cast(g, p, c, 0, "RW") {
        return Ok(false);
    }
    if !crate::engine::mana::pay_cast(g, p, c, 0, "RW")?.checked() {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    let aimed = Ctx { face: Some(q), ..Ctx::default() };
    if let Some((who, now)) = cast_window(g, p, c, "hand", aimed, 6.0, vec![])? {
        lose_life(g, now.face.unwrap_or(q), 4, Some(who), "burn", Some(true))?;
        g.player_mut(p).gy.push(c);
    }
    Ok(true)
}

// ================================================================== ability locks
/// the cards whose mana ability is hand-written (it reaches `ability_locked` instead of the mana code)
const HAND_WRITTEN_MANA_ABILITIES: &[&str] = &["Bog Witch"];

/// a Phyrexian Revoker on the battlefield names `name` (its text has no mana-ability exception, unlike Pithing Needle's)
pub(crate) fn revoker_names(g: &Game, name: &str) -> bool {
    g.players.iter().any(|q| {
        q.perms.iter().any(|&m| {
            let x = g.perm(m);
            x.on_bf
                && !x.phased
                && !x.neutered
                && x.cd.is_some_and(|c| &*g.db.get(c).name == "Phyrexian Revoker")
                && crate::impls::t6_stax::needle_name(g, m).is_some_and(|c| &*g.db.get(c).name == name)
        })
    })
}

/// rules.ability_locked: can src's activated abilities not be used right now? (Arrest, Encrust; Collector Ouphe /
/// Karn: artifacts; Cursed Totem: creatures; Grand Abolisher: nothing of yours during its controller's turn)
pub fn ability_locked(g: &Game, src: PermId, p: PlayerId) -> bool {
    let name = g.perm(src).name;
    if crate::impls::t6_stax::needle_stops(g, name) {
        // Pithing Needle: not a mana ability (those go through the mana code). A hand-written mana ability (Bog Witch's)
        // does not, so the Needle spares it; Phyrexian Revoker has no such exception
        if !HAND_WRITTEN_MANA_ABILITIES.contains(&name) || revoker_names(g, name) {
            return true;
        }
    }
    if g.locks_used
        && (crate::engine::cast::abilities_locked(g, p) || crate::engine::cast::split_second_up(g))
        && !HAND_WRITTEN_MANA_ABILITIES.contains(&name)
    {
        return true; // Abeyance / split second: not mana abilities (those go through the mana code; Bog Witch's is hand-written)
    }
    if !g.auras.is_empty() && crate::cardcode::locked(g, src, "noact") {
        return true;
    }
    let x = g.perm(src);
    if g.hooks.is_empty() || x.cd.is_none() && !g.is_creature(src) {
        return false;
    }
    let art = of_type(g, src, Types::ARTIFACT);
    for q in g.players.iter().filter(|q| q.alive) {
        for &m in &q.perms {
            let y = g.perm(m);
            if y.cd.is_none() || y.phased || y.neutered {
                continue;
            }
            match name_of(g, m) {
                "Collector Ouphe" if art => return true,
                "Karn, the Great Creator" if art && p != q.id => return true,
                "Cursed Totem" if g.is_creature(src) => return true,
                // --- Tiers 1/2 (kaalia-sythis): activated abilities of creatures your opponents control
                "Drana and Linvala" if p != q.id && g.is_creature(src) => {
                    return true;
                }
                // Oracle: abilities of artifacts, creatures and enchantments. (Only Sephiroth's own Abolisher is held to the
                // type list; the pool decks keep the old blanket lock)
                "Grand Abolisher" if p != q.id && g.active == Some(q.id) => {
                    if q.key != "seph" || art || g.is_creature(src) || of_type(g, src, Types::ENCHANTMENT) {
                        return true;
                    }
                }
                // --- Tiers 4/5 (winota): Myrel: abilities of artifacts, creatures and enchantments on its turn
                "Myrel, Shield of Argive"
                    if p != q.id
                        && g.active == Some(q.id)
                        && (art || g.is_creature(src) || of_type(g, src, Types::ENCHANTMENT)) =>
                {
                    return true;
                }
                _ => {}
            }
        }
    }
    false
}

/// `ability_locked` for a card of p's that is not on the battlefield yet: would a lock that stands now stop its activated
/// abilities there, on p's own turn? (Pithing Needle and Phyrexian Revoker by name, Collector Ouphe and Karn artifacts,
/// Cursed Totem and Drana and Linvala creatures)
pub fn card_ability_locked(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    let name: &str = &d.name;
    if crate::impls::t6_stax::needle_stops(g, name)
        && (!HAND_WRITTEN_MANA_ABILITIES.contains(&name) || revoker_names(g, name))
    {
        return true;
    }
    let artifact = d.types.has(Types::ARTIFACT);
    g.players.iter().filter(|q| q.alive).any(|q| {
        q.perms.iter().any(|&m| {
            let y = g.perm(m);
            if y.cd.is_none() || y.phased || y.neutered {
                return false;
            }
            match name_of(g, m) {
                "Collector Ouphe" => artifact,
                "Karn, the Great Creator" => artifact && p != q.id,
                "Cursed Totem" => d.creature,
                "Drana and Linvala" => d.creature && p != q.id,
                _ => false,
            }
        })
    })
}

// ================================================================== emblems
/// rules.emblem_cast: Chandra's emblem (5 damage per spell), Venser's (exile a permanent per spell)
pub fn emblem_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    if g.player(p).emblems.contains(&"chandra") {
        let t = best_opp_creature(g, p, |g, m| {
            etgh(g, m) <= crate::engine::damage::amount(g, Some(p), None, g.perm(m).owner, 5)
        });
        let lethal = crate::engine::choice::target_opps(g, p)
            .into_iter()
            .find(|&q| crate::engine::life::damage_kills(g, Some(p), None, q, 5));
        if let Some(q) = lethal {
            lose_life(g, q, 5, Some(p), "burn", Some(true))?;
        } else if let Some(t) = t.filter(|&t| pval(g, t) >= 4.0) {
            apply_removal(g, Some(p), t, "dmg5", None)?;
        } else {
            let opps = crate::engine::choice::target_opps(g, p);
            if let Some(q) = crate::engine::life::lowest_face(g, &opps) {
                lose_life(g, q, 5, Some(p), "burn", Some(true))?;
            }
        }
    }
    if g.player(p).emblems.contains(&"venser") {
        if let Some(t) = best_opp_nonland(g, p, |_, _| true).filter(|&t| pval(g, t) >= 1.0) {
            apply_removal(g, Some(p), t, "exile", None)?;
        }
    }
    crate::impls::t12_lathril::tyvar_emblem_cast(g, p, c)?; // --- Tiers 1/2 (lathril): Tyvar Kell's emblem
    crate::impls::card_models3::ajani_emblem_cast(g, p, c)?; // --- card-models-3: Ajani, Sleeper Agent
    Ok(())
}

/// rules.emblem_draw: Teferi's emblem exiles an opposing permanent whenever you draw
pub fn emblem_draw(g: &mut Game, p: PlayerId) -> Res {
    if !g.player(p).emblems.contains(&"teferi") {
        return Ok(());
    }
    let target = if crate::human::is_human(g, p) {
        // "exile target permanent an opponent controls": a land too
        let cols = crate::cards::Colors::default();
        let cands = crate::human::cards::any_target(g, p, cols, &|m| g.perm(m).owner != p);
        let prompt = "Teferi's emblem: exile which permanent?";
        crate::human::cards::pick_perm(g, p, "target", prompt, &cands, None)?
    } else {
        best_opp_nonland(g, p, |_, _| true)
    };
    if let Some(t) = target {
        apply_removal(g, Some(p), t, "exile", None)?;
    }
    Ok(())
}

/// rules.emblem_combat: Vraska's emblem (combat damage makes a player lose), Kaito's (a creature from the library)
pub fn emblem_combat(g: &mut Game, p: PlayerId, a: PermId, d: PlayerId, dmg: i32) -> Res {
    if dmg <= 0 || !g.is_creature(a) {
        return Ok(());
    }
    if g.player(p).emblems.contains(&"vraska") && g.player(d).alive {
        crate::glog!(g, "    Vraska's emblem: {} loses the game", pname(g, d));
        let pl = g.player_mut(d);
        pl.life = 0;
        pl.last_src = Some(p);
        check_state(g)?;
    }
    if g.player(p).emblems.contains(&"kaito") {
        let ub = |g: &Game, c: CardId| {
            let x = g.db.get(c);
            x.creature && (x.colors.has('U') || x.colors.has('B'))
        };
        let got =
            crate::engine::zones::search_cards(g, p, 1, "Kaito's emblem: search for a creature", &ub, &mut |g, cs| {
                first_max(cs, |c| (g.db.get(c).bomb, card_worth(g, p, c, false))).into_iter().collect()
            })?;
        for c in got {
            enter(g, p, c, Enter::default())?;
        }
    }
    Ok(())
}

/// rules.dovin_blocked: Dovin, Hand of Control's -1: damage to and from m is prevented until its controller's next
/// turn
pub fn dovin_blocked(g: &Game, m: PermId) -> bool {
    match g.perm(m).data.get(DataKey::Dovin) {
        Some(Val::List(v)) => match v.as_slice() {
            [Val::Player(q), Val::Int(t)] => g.player(*q).alive && g.player(*q).turns as i64 == *t,
            _ => false,
        },
        _ => false,
    }
}

// ================================================================== single-card clauses
/// Nature's Claim: its controller gains 4 life
fn natures_claim(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let t = ctx
        .target
        .or_else(|| best_opp_nonland(g, p, |g, m| of_type(g, m, Types::ARTIFACT) || of_type(g, m, Types::ENCHANTMENT)));
    if let Some(t) = t.filter(|&t| g.perm(t).on_bf) {
        let q = g.perm(t).owner;
        apply_removal(g, Some(p), t, "destroy", Some(c))?;
        gain(g, q, 4)?;
    }
    Ok("gy")
}

/// Tithe Taker: afterlife 1
fn tithe_afterlife(g: &mut Game, _src: Src, m: PermId, _cause: Sym) -> Res {
    let o = g.perm(m).owner;
    if trigger_window(g, o, Some(m), "create a 1/1 flying Spirit", None)? {
        let spec =
            Tokens { fly: true, color: Some(Colors::from_letters("W")), types: vec!["spirit"], ..Tokens::new(1, 1) };
        make_tokens(g, o, spec)?;
    }
    Ok(())
}

/// rules.evasion_blocked: extra blocking restrictions: fear, Amrou Seekers, Signal Pest, Legion Loyalist's battalion
/// (tokens can't block), intimidate, protection from creature types
pub fn evasion_blocked(g: &Game, b: PermId, a: PermId) -> bool {
    // "Brazen Borrower can block only creatures with flying."
    let flies = |m: PermId| g.perm(m).fly || crate::dsl::has_kw(g, m, "flying");
    if name_of(g, b) == "Brazen Borrower // Petty Theft" && !flies(a) {
        return true;
    }
    if g.perm(a).cd.is_none() {
        return false;
    }
    let art_or = |col: char| of_type(g, b, Types::ARTIFACT) || colors_of(g, b).has(col);
    match name_of(g, a) {
        "Shriekmaw" if !art_or('B') => return true,
        "Amrou Seekers" if !art_or('W') => return true,
        "Signal Pest" => {
            let y = g.perm(b);
            let reach = y.cd.is_some_and(|c| g.db.get(c).tag(Tag::Reach));
            if !(y.fly || reach || crate::dsl::has_kw(g, b, "flying") || crate::dsl::has_kw(g, b, "reach")) {
                return true;
            }
        }
        _ => {}
    }
    if name_of(g, a) == "Paladin of Predation" && crate::engine::values::epow(g, b) <= 2 {
        return true; // can't be blocked by creatures with power 2 or less
    }
    if crate::impls::green_cards::unblockable_by(g, b, a) {
        return true; // Silhana Ledgewalker: only creatures with flying block it
    }
    if g.perm(b).token && g.player(g.perm(a).owner).loyalist_turn == Some(g.turn_stamp()) {
        return true; // Legion Loyalist
    }
    if equipped(g, a, Tag::Nim) && !art_or('B') {
        return true; // intimidate
    }
    if crate::dsl::has_kw(g, a, "fear") && !art_or('B') {
        return true; // fear: only artifact and black creatures can block
    }
    if crate::dsl::has_kw(g, a, "intimidate")
        && !of_type(g, b, Types::ARTIFACT)
        && !"WUBRG".chars().any(|ch| colors_of(g, a).has(ch) && colors_of(g, b).has(ch))
    {
        return true; // intimidate: only artifact creatures and creatures sharing a colour can block
    }
    super::rules2::prot_unblockable(g, b, a)
}

/// Brimaz: a 1/1 Cat blocking with it
fn brimaz_block(
    g: &mut Game,
    src: Src,
    _p: PlayerId,
    _atk: &[PermId],
    d: PlayerId,
    assign: &mut Vec<(PermId, PermId)>,
) -> Res {
    if g.perm(src).owner == d
        && assign.iter().any(|x| x.1 == src)
        && trigger_window(g, d, Some(src), "create a blocking 1/1 Cat", None)?
    {
        let spec = Tokens { color: Some(Colors::from_letters("W")), types: vec!["cat"], ..Tokens::new(1, 1) };
        make_tokens(g, d, spec)?;
    }
    Ok(())
}

/// Allosaurus Shepherd: your green spells can't be countered
fn shepherd(g: &Game, src: Src, p: PlayerId, c: CardId) -> bool {
    p == g.perm(src).owner && g.db.get(c).colors.has('G')
}

/// rules.ezuri_regen: {G}: regenerate another Elf (saves valuable Elves)
pub fn ezuri_regen(g: &mut Game, m: PermId) -> Res<bool> {
    let p = g.perm(m).owner;
    if !has_type(g, m, "elf") || name_of(g, m) == "Ezuri, Renegade Leader" {
        return Ok(false);
    }
    if !g.player(p).perms.iter().any(|&x| !g.perm(x).phased && name_of(g, x) == "Ezuri, Renegade Leader") {
        return Ok(false);
    }
    let worth = crate::human::is_human(g, p) || pval(g, m) >= 3.0;
    let what = format!("Ezuri: regenerate {}", g.perm(m).name);
    if !worth || crate::human::mana::may_pay(g, p, &[(0, "G")], &what)?.is_none() {
        return Ok(false);
    }
    crate::engine::zones::regenerated(g, m);
    crate::glog!(g, "    Ezuri regenerates {}", g.perm(m).name);
    Ok(true)
}

/// Mirkwood Bats: creating tokens drains each opponent
fn bats_make(g: &mut Game, src: Src, p: PlayerId, _kinds: &[Sym], n: i32) -> Res {
    if g.perm(src).owner == p && trigger_window(g, p, Some(src), &format!("each opponent loses {n} life"), None)? {
        for q in g.opps(p).collect::<Vec<_>>() {
            lose_life(g, q, n, Some(p), "drain", None)?;
        }
    }
    Ok(())
}

/// Bloodchief's Thirst as it's cast (a SELF_CAST hook): is it kicked? Bloodchief's Thirst is {B} with kicker {2}{B};
/// both the AI and a person pay the printed {B}, adding the optional {2}{B} only for a target with mana value 3 or
/// more (ai/brain::cast_removal, human/legal::target_extra_cost). Record that choice here for the resolve.
fn thirst_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let target = g.cur_cast.as_ref().filter(|x| x.0 == c).and_then(|x| x.1.target);
    let needs = target.is_some_and(|t| g.perm(t).cd.is_some() && crate::engine::values::mv_of(g, t) > 2);
    g.player_mut(p).thirst_kicked = needs;
    Ok(())
}

/// Bloodchief's Thirst: destroys a creature or planeswalker with mana value 2 or less, or anything when kicked
/// (kicked when the target needs it and the mana is there).
/// Fix (Rust only): Python reads `getattr(p, 'thirst_kicked', False)`, which nothing sets, so a target with mana value
/// 3 or more (chosen only when the kicker mana is there, and paid for) was never destroyed. The kick is recorded by
/// `thirst_cast` as it's cast.
fn thirst(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let Some(t) = ctx.target.filter(|&t| g.perm(t).on_bf) else { return Ok("gy") };
    let mv = crate::engine::values::mv_of(g, t);
    let kicked = g.player(p).thirst_kicked;
    if mv > 2 && !kicked {
        return Ok("gy");
    }
    apply_removal(g, Some(p), t, "destroy", Some(c))?;
    Ok("gy")
}

// ================================================================== more mana sources
/// Mox Amber: mana only while you control a legendary creature or planeswalker
fn moxamber(g: &Game, p: PlayerId, _m: PermId) -> u32 {
    g.player(p).perms.iter().any(|&x| {
        let y = g.perm(x);
        y.cd.is_some_and(|c| g.db.get(c).tag(Tag::Leg))
            && (g.is_creature(x) || card_is(g, x, Types::PLANESWALKER))
            && !y.phased
    }) as u32
}

/// Mox Opal: metalcraft: mana only with three or more artifacts. `values::artifact_count` counts them all: artifact cards and
/// tokens, artifact lands, and the Treasure, Food, Clue and Blood tokens (counters on the player: Dockside Extortionist's
/// Treasures make metalcraft)
fn moxopal(g: &Game, p: PlayerId, _m: PermId) -> u32 {
    (crate::engine::values::artifact_count(g, p) >= 3) as u32
}

/// Sanctum Weaver: {T}: X mana of one colour, X = enchantments you control
fn sanctum_weaver(g: &Game, p: PlayerId, _m: PermId) -> u32 {
    g.player(p).perms.iter().filter(|&&x| card_is(g, x, Types::ENCHANTMENT) && !g.perm(x).phased).count() as u32
}

/// Goldspan Dragon: a Treasure when it attacks
fn goldspan_atk(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if p == g.perm(src).owner && atk.contains(&src) && trigger_window(g, p, Some(src), "create a Treasure", None)? {
        add_treasure(g, p, 1)?;
    }
    Ok(vec![])
}

/// Goldspan Dragon: "Whenever it attacks or becomes the target of a spell, create a Treasure token." m is a permanent a
/// spell targets as it is cast (`card_models3::spell_targeted`, from `cast::cast_card`; any player's spell, so an
/// opponent's removal aimed at the Dragon makes its owner a Treasure; a copy of a spell is one too: `cast::copy_spell`,
/// `cast_spell_copy`). Spells whose target is chosen only as they
/// resolve (and abilities, which the card doesn't mention) don't count.
pub fn goldspan_targeted(g: &mut Game, m: PermId) -> Res {
    if !g.perm(m).on_bf || g.perm(m).phased || g.perm(m).name != "Goldspan Dragon" {
        return Ok(());
    }
    let o = g.perm(m).owner;
    for _ in 0..1 + crate::engine::stack::extra_for(g, m) {
        if trigger_window(g, o, Some(m), "create a Treasure", None)? {
            add_treasure(g, o, 1)?;
        }
    }
    Ok(())
}

/// Goldspan Dragon: your Treasures tap for two mana
fn goldspan_bonus(g: &Game, src: Src, p: PlayerId) -> i32 {
    (p == g.perm(src).owner) as i32
}

// ================================================================== Mystic Remora
/// draws when an opponent casts a noncreature spell unless they can spare {4}
fn remora(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let o = g.perm(src).owner;
    if g.player(o).novel_outlets
        && !crate::human::is_human(g, o)
        && g.player(o).library.is_empty()
        && !crate::engine::repl::labman(g, o)
    {
        return Ok(());
    }
    let d = g.db.get(c);
    if caster == o || d.creature || d.land {
        return Ok(());
    }
    let name = format!("draw a card unless {} pays {{4}}", pname(g, caster));
    if !crate::engine::stack::may_window(g, o, Some(src), &name, None)? {
        return Ok(());
    }
    if human_of(g, caster).is_some() {
        if choices::pay_tax(g, caster, 4, "Mystic Remora (or its owner draws a card)")? {
            return Ok(());
        }
    } else if crate::cardcode::spare_after(g, caster, 4) && pay(g, caster, 4, "", false)?.ok() {
        crate::t6stats::flow_tax(g, o, "Mystic Remora", true); // --- ai-flow
        return Ok(());
    }
    crate::t6stats::flow_tax(g, o, "Mystic Remora", false); // --- ai-flow
    draw(g, o, 1, false)
}

/// cumulative upkeep {1} (kept three turns)
pub fn remora_age(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner || !trigger_window(g, p, Some(src), "cumulative upkeep {1}", None)? {
        return Ok(());
    }
    let age = g.perm(src).data.int(DataKey::Age) + 1;
    g.perm_mut(src).data.set(DataKey::Age, Val::Int(age));
    if human_of(g, p).is_some() {
        // practice mode: pay the cumulative upkeep, or sacrifice
        if choices::pay_tax(g, p, age as u32, &format!("Mystic Remora (cumulative upkeep, {age} age counters)"))? {
            return Ok(());
        }
        crate::glog!(g, "    {} sacrifices Mystic Remora (cumulative upkeep {})", pname(g, p), age);
        leave(g, src)?;
        to_zone_card(g, src, Zone::Gy);
        return Ok(());
    }
    if !(age <= 3 && can_pay(g, p, age as u32, "", false) && pay(g, p, age as u32, "", false)?.ok()) {
        crate::glog!(g, "    {} sacrifices Mystic Remora (cumulative upkeep {})", pname(g, p), age);
        leave(g, src)?;
        to_zone_card(g, src, Zone::Gy);
    }
    Ok(())
}

// ================================================================== planeswalker ultimates and emblems
/// rules.give_emblem
pub fn give_emblem(g: &mut Game, p: PlayerId, kind: Sym) {
    let e = &mut g.player_mut(p).emblems;
    if !e.contains(&kind) {
        e.push(kind);
    }
}

/// Chandra, Torch of Defiance -7: emblem (5 damage per spell you cast). For t4's walker list.
pub const CHANDRA_ULT: WalkerAb = WalkerAb {
    delta: -7,
    label: "emblem",
    val: |_, _, _| Some(9.0),
    eff: |g, p, _| {
        give_emblem(g, p, "chandra");
        Ok(())
    },
};

/// Vraska, Golgari Queen -9: emblem (combat damage makes a player lose)
pub const VRASKA_ULT: WalkerAb = WalkerAb {
    delta: -9,
    label: "emblem",
    val: |_, _, _| Some(12.0),
    eff: |g, p, _| {
        give_emblem(g, p, "vraska");
        Ok(())
    },
};

/// Teferi, Hero of Dominaria -8: emblem (exile an opposing permanent whenever you draw). For common's walker list.
pub const TEFERI_ULT: WalkerAb = WalkerAb {
    delta: -8,
    label: "emblem",
    val: |_, _, _| Some(10.0),
    eff: |g, p, _| {
        give_emblem(g, p, "teferi");
        Ok(())
    },
};

/// Kaito Shizuki -7: emblem (combat damage puts a creature from your library onto the battlefield). For t4's list.
pub const KAITO_ULT: WalkerAb = WalkerAb {
    delta: -7,
    label: "emblem",
    val: |_, _, _| Some(8.0),
    eff: |g, p, _| {
        give_emblem(g, p, "kaito");
        Ok(())
    },
};

/// Tamiyo, Field Researcher -7: draw three and cast spells from hand for free
fn tamiyo_ult(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    draw(g, p, 3, false)?;
    give_emblem(g, p, "tamiyo");
    Ok(())
}

pub const TAMIYO_ULT: WalkerAb =
    WalkerAb { delta: -7, label: "draw three and emblem", val: |_, _, _| Some(10.0), eff: tamiyo_ult };

// ------------------------------------------------------------------ Liliana's piles and keeps: everything a player controls
/// one thing a player controls, as Liliana of the Veil's piles and Liliana, Dreadhorde General's ultimate see it: a
/// permanent (a land too) or one of the counted tokens (Treasure, Clue, Food, Blood: kept as counts on the player)
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stuff {
    Perm(PermId),
    Token(&'static str),
}

const TOKEN_KINDS: [&str; 4] = ["Treasure", "Clue", "Food", "Blood"];

fn token_count(g: &Game, q: PlayerId, kind: &str) -> u32 {
    let pl = g.player(q);
    match kind {
        "Treasure" => pl.treasures,
        "Clue" => pl.clues,
        "Food" => pl.foods,
        _ => pl.bloods,
    }
}

/// everything q controls that isn't phased out: its permanents, its lands, one entry per token
pub fn stuff_of(g: &Game, q: PlayerId) -> Vec<Stuff> {
    let pl = g.player(q);
    let mut v: Vec<Stuff> =
        pl.perms.iter().chain(pl.lands.iter()).copied().filter(|&m| !g.perm(m).phased).map(Stuff::Perm).collect();
    for k in TOKEN_KINDS {
        v.extend(std::iter::repeat_n(Stuff::Token(k), token_count(g, q, k) as usize));
    }
    v
}

/// what keeping `s` is worth to q (the scale of `pval`): a land about a mana, a token a little
pub fn stuff_value(g: &Game, q: PlayerId, s: Stuff) -> f64 {
    match s {
        Stuff::Token("Treasure") => 0.6,
        Stuff::Token("Clue") => 0.4,
        Stuff::Token(_) => 0.2,
        Stuff::Perm(m) if g.player(q).lands.contains(&m) => {
            let d = g.db.get(g.perm(m).card());
            let cols = crate::engine::mana::land_colors_added(g, q, m).count() as f64;
            1.0 + 0.05 * cols + (d.tags.int(Tag::Amt).unwrap_or(1) - 1).max(0) as f64 + pval(g, m)
        }
        Stuff::Perm(m) => pval(g, m),
    }
}

fn stuff_name(g: &Game, s: Stuff) -> String {
    match s {
        Stuff::Token(k) => format!("{k} token"),
        Stuff::Perm(m) => g.perm(m).name.to_string(),
    }
}

/// "Swamp x4, Sol Ring": the names in a pile with repeats counted (an empty pile reads "(nothing)")
pub(crate) fn stuff_list(g: &Game, v: &[Stuff]) -> String {
    let mut names: Vec<(String, usize)> = vec![];
    for &s in v {
        let n = stuff_name(g, s);
        match names.iter_mut().find(|x| x.0 == n) {
            Some(x) => x.1 += 1,
            None => names.push((n, 1)),
        }
    }
    if names.is_empty() {
        return "(nothing)".to_string();
    }
    names.iter().map(|(n, k)| if *k > 1 { format!("{n} x{k}") } else { n.clone() }).collect::<Vec<_>>().join(", ")
}

/// is `s` of permanent type `t`? (the Treasure, Clue and Food tokens are artifacts; a land counts as a land)
fn stuff_is(g: &Game, s: Stuff, t: Types) -> bool {
    match s {
        Stuff::Token(_) => t == Types::ARTIFACT,
        Stuff::Perm(m) => {
            let x = g.perm(m);
            (t == Types::CREATURE && g.is_creature(m))
                || crate::engine::values::ptypes(g, m).has(t)
                || (x.cd.is_none()
                    && ((t == Types::PLANESWALKER && x.ttypes.contains(&"planeswalker"))
                        || (t == Types::LAND && x.ttypes.contains(&"land"))))
        }
    }
}

/// q sacrifices `s` (a permanent dies, a land goes with its triggers, one token of the kind is removed)
fn sac_stuff(g: &mut Game, q: PlayerId, s: Stuff) -> Res {
    match s {
        Stuff::Perm(m) if g.player(q).lands.contains(&m) => super::t3_korvold::sac_given_land(g, q, m),
        Stuff::Perm(m) => {
            if controls(g, q, m) {
                die(g, m, "sac")?;
            }
            Ok(())
        }
        Stuff::Token(k) => {
            if token_count(g, q, k) == 0 {
                return Ok(());
            }
            match k {
                "Treasure" => g.player_mut(q).sac_treasure(),
                "Clue" => g.player_mut(q).clues -= 1,
                "Food" => g.player_mut(q).foods -= 1,
                _ => g.player_mut(q).bloods -= 1,
            }
            if !g.hooks.is_empty() {
                crate::engine::hooks::fire_trigger(
                    g,
                    Event::Sacrifice,
                    crate::hooks::Call::Sacrifice { p: q, what: crate::hooks::Sacrificed::Token(k) },
                )?;
            }
            Ok(())
        }
    }
}

/// Liliana of the Veil -6: "Separate all permanents target player controls into two piles. That player sacrifices all
/// permanents in the pile of their choice." The opponent with the most on the table is the target. The caster splits
/// everything (lands and tokens too) so the better pile is as poor as it can be (the heaviest first, each to the
/// lighter pile); the chooser sacrifices the pile it would rather lose and keeps the other. A person casting it names
/// the target and may split the piles (`human::walkers`): they call `lotv_ult_at` with their own.
fn lotv_ult(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let Some(q) = lotv_ult_target(g, p) else { return Ok(()) };
    let piles = lotv_piles(g, q);
    lotv_ult_at(g, p, q, piles)
}

/// the AI's target for Liliana's -6: the opponent with the most on the table
pub(crate) fn lotv_ult_target(g: &Game, p: PlayerId) -> Option<PlayerId> {
    let opps: Vec<PlayerId> = g.opps(p).collect();
    max_by(&opps, |q| g.player(q).perms.iter().map(|&m| pval(g, m)).psum())
}

/// the value-balanced split of everything q controls: the heaviest first, each to the lighter pile
pub(crate) fn lotv_piles(g: &Game, q: PlayerId) -> (Vec<Stuff>, Vec<Stuff>) {
    let mut items: Vec<(Stuff, f64)> = stuff_of(g, q).into_iter().map(|s| (s, stuff_value(g, q, s))).collect();
    items.sort_by(|x, y| y.1.total_cmp(&x.1));
    let (mut a, mut b): (Vec<Stuff>, Vec<Stuff>) = (vec![], vec![]);
    let (mut sa, mut sb) = (0.0, 0.0);
    for (s, v) in items {
        if sa <= sb {
            a.push(s);
            sa += v;
        } else {
            b.push(s);
            sb += v;
        }
    }
    (a, b)
}

/// the resolution of Liliana's -6 for the piles `(a, b)` of q's permanents: q sacrifices the pile it chooses (a person
/// is asked; an AI seat gives up the pile worth less to it)
pub(crate) fn lotv_ult_at(g: &mut Game, _p: PlayerId, q: PlayerId, piles: (Vec<Stuff>, Vec<Stuff>)) -> Res {
    let (a, b) = piles;
    let sa: f64 = a.iter().fold(0.0, |t, &s| t + stuff_value(g, q, s));
    let sb: f64 = b.iter().fold(0.0, |t, &s| t + stuff_value(g, q, s));
    let lose_a = if crate::human::is_human(g, q) {
        // practice mode: the caster separated the piles; the person picks the pile they sacrifice
        let labels = vec![format!("Pile 1: {}", stuff_list(g, &a)), format!("Pile 2: {}", stuff_list(g, &b))];
        crate::human::choices::choose_one(g, q, "choose", "Liliana of the Veil: sacrifice which pile?", &labels)? == 0
    } else {
        sa < sb // the chooser keeps the pile worth more to it
    };
    crate::glog!(
        g,
        "    {} sacrifices pile {}: {}",
        pname(g, q),
        if lose_a { 1 } else { 2 },
        stuff_list(g, if lose_a { &a } else { &b })
    );
    for s in if lose_a { a } else { b } {
        sac_stuff(g, q, s)?;
    }
    Ok(())
}

pub const LOTV_ULT: WalkerAb =
    WalkerAb { delta: -6, label: "split permanents", val: |g, p, _| g.opps(p).next().map(|_| 8.0), eff: lotv_ult };

/// the permanent types Liliana, Dreadhorde General's ultimate asks for
const LDG_TYPES: [Types; 5] = [Types::ARTIFACT, Types::CREATURE, Types::ENCHANTMENT, Types::PLANESWALKER, Types::LAND];

/// the set of permanents (and tokens) q keeps from "choose a permanent of each permanent type you control": one pick
/// for each type that is present, one permanent may serve several types, and the AI takes the picks whose distinct
/// permanents are worth the most. Each type's best few are enough: the other types use at most `types - 1` others.
fn ldg_keep(g: &Game, q: PlayerId, stuff: &[Stuff]) -> Vec<Stuff> {
    let mut lists: Vec<Vec<Stuff>> = vec![];
    for t in LDG_TYPES {
        let mut c: Vec<Stuff> = vec![];
        for &s in stuff {
            if stuff_is(g, s, t) && !c.contains(&s) {
                c.push(s); // (a token kind is one candidate however many there are)
            }
        }
        if !c.is_empty() {
            c.sort_by(|a, b| stuff_value(g, q, *b).total_cmp(&stuff_value(g, q, *a)));
            lists.push(c);
        }
    }
    let k = lists.len();
    for l in &mut lists {
        l.truncate(k);
    }
    fn go(g: &Game, q: PlayerId, lists: &[Vec<Stuff>], at: usize, cur: &mut Vec<Stuff>, best: &mut (f64, Vec<Stuff>)) {
        if at == lists.len() {
            let v: f64 = cur.iter().map(|&s| stuff_value(g, q, s)).sum();
            if v > best.0 {
                *best = (v, cur.clone());
            }
            return;
        }
        for &s in &lists[at] {
            let added = !cur.contains(&s);
            if added {
                cur.push(s);
            }
            go(g, q, lists, at + 1, cur, best);
            if added {
                cur.pop();
            }
        }
    }
    let mut best = (f64::NEG_INFINITY, vec![]);
    go(g, q, &lists, 0, &mut vec![], &mut best);
    best.1
}

/// Liliana, Dreadhorde General -9: "Each opponent chooses a permanent they control of each permanent type and
/// sacrifices the rest." An AI opponent keeps the set worth the most (`ldg_keep`); a person chooses.
fn ldg_ult(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    for q in g.opps(p).collect::<Vec<_>>() {
        if crate::human::is_human(g, q) {
            ldg_person(g, q)?;
            continue;
        }
        let stuff = stuff_of(g, q);
        let keep = ldg_keep(g, q, &stuff);
        crate::glog!(g, "    {} keeps {}", pname(g, q), stuff_list(g, &keep));
        let mut kept_token: Vec<&str> = vec![];
        for s in stuff {
            let spare = match s {
                Stuff::Perm(_) => !keep.contains(&s),
                Stuff::Token(k) => {
                    // one of a kind stays if the kind was chosen
                    if keep.contains(&s) && !kept_token.contains(&k) {
                        kept_token.push(k);
                        false
                    } else {
                        true
                    }
                }
            };
            if spare {
                sac_stuff(g, q, s)?;
            }
        }
    }
    Ok(())
}

/// Liliana, Dreadhorde General -9 for a person: they choose a permanent of each permanent type they control (one
/// permanent can be the choice for several types; a Treasure, Clue, Food or Blood token is an artifact, and one token
/// of its kind stays if it is chosen) and sacrifice the rest
fn ldg_person(g: &mut Game, q: PlayerId) -> Res {
    let stuff = stuff_of(g, q);
    let mut keep: Vec<Stuff> = vec![];
    let names = [
        (Types::ARTIFACT, "artifact"),
        (Types::CREATURE, "creature"),
        (Types::ENCHANTMENT, "enchantment"),
        (Types::PLANESWALKER, "planeswalker"),
        (Types::LAND, "land"),
    ];
    for (t, label) in names {
        if keep.iter().any(|&s| stuff_is(g, s, t)) {
            continue; // a permanent already kept is of this type
        }
        let mut cands: Vec<Stuff> = vec![];
        for &s in &stuff {
            if stuff_is(g, s, t) && !cands.contains(&s) {
                cands.push(s); // (a token kind is one candidate however many there are)
            }
        }
        let pick = match cands.len() {
            0 => continue,
            1 => cands[0],
            _ => {
                let labels: Vec<String> = cands
                    .iter()
                    .map(|&s| match s {
                        Stuff::Perm(m) => crate::human::legal::describe_target(g, q, crate::human::Target::Perm(m)),
                        Stuff::Token(_) => stuff_name(g, s),
                    })
                    .collect();
                let prompt = format!("Liliana, Dreadhorde General: choose the {label} you keep");
                choices::choose(g, q, "choose", &prompt, &labels, None, None)?.map_or(cands[0], |k| cands[k])
            }
        };
        keep.push(pick);
    }
    let mut kept_token: Vec<&str> = vec![];
    for s in stuff {
        let spare = match s {
            Stuff::Perm(_) => !keep.contains(&s),
            Stuff::Token(k) => {
                if keep.contains(&s) && !kept_token.contains(&k) {
                    kept_token.push(k);
                    false
                } else {
                    true
                }
            }
        };
        if spare {
            sac_stuff(g, q, s)?;
        }
    }
    Ok(())
}

pub const LDG_ULT: WalkerAb =
    WalkerAb { delta: -9, label: "each opponent keeps one of each type", val: |_, _, _| Some(12.0), eff: ldg_ult };

/// Jace, the Mind Sculptor -12: the most threatening opponent's library is exiled; its hand becomes its library
fn jtms_ult(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let legal = crate::engine::choice::target_opps(g, p);
    let Some(q) = crate::engine::zones::max_by(&legal, |q| crate::engine::values::threat(g, p, q)) else {
        return Ok(());
    };
    let pl = g.player_mut(q);
    let lib = std::mem::take(&mut pl.library);
    pl.exile.extend(lib);
    pl.library = std::mem::take(&mut pl.hand);
    shuffle_only(g, q);
    crate::glog!(g, "    Jace exiles {}'s library", pname(g, q));
    Ok(())
}

pub const JTMS_ULT: WalkerAb =
    WalkerAb { delta: -12, label: "exile a library", val: |_, _, _| Some(10.0), eff: jtms_ult };

/// Karn Liberated -14: restart the game with Karn's exiled cards (read as a win)
fn karn_ult(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    crate::glog!(g, "    Karn Liberated restarts the game");
    for q in g.opps(p).collect::<Vec<_>>() {
        let pl = g.player_mut(q);
        pl.life = 0;
        pl.last_src = Some(p);
    }
    check_state(g)
}

pub const KARN_ULT: WalkerAb =
    WalkerAb { delta: -14, label: "restart the game", val: |_, _, _| Some(15.0), eff: karn_ult };

/// rules._ugin_ult: Ugin, the Spirit Dragon -10: gain 7, draw 7, then up to seven permanents from hand onto the
/// battlefield, the best first (one an earlier one's enter trigger made you discard is skipped)
pub fn ugin_ult(g: &mut Game, p: PlayerId, _src: Option<PermId>) -> Res {
    gain(g, p, 7)?;
    draw(g, p, 7, false)?;
    let mut cs: Vec<CardId> =
        g.player(p).hand.iter().copied().filter(|&c| g.db.get(c).perm && !g.db.get(c).land).collect();
    sort_desc(&mut cs, |c| card_worth(g, p, c, false));
    for c in cs.into_iter().take(7) {
        if !remove_card(&mut g.player_mut(p).hand, c) {
            continue; // an earlier one's enter trigger made you discard it
        }
        enter(g, p, c, Enter::default())?;
    }
    Ok(())
}

pub const UGIN_ULT: WalkerAb = WalkerAb {
    delta: -10,
    label: "gain 7, draw 7, put 7 permanents",
    val: |_, _, _| Some(12.0),
    eff: |g, p, src| ugin_ult(g, p, Some(src)),
};

/// Nissa, Who Shakes the World -8: every Forest from the library onto the battlefield tapped (the emblem, lands
/// indestructible, is recorded in Python as `p.nissa_emblem`, which nothing reads)
fn nissa_ult(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let forests: Vec<CardId> = searchable(g, p)
        .into_iter()
        .filter(|&c| {
            let d = g.db.get(c);
            d.land && (&*d.name == "Forest" || d.has_subtype("forest"))
        })
        .collect();
    let any = forests.len();
    if crate::engine::zones::agent_search(g, p, &forests, any, "search for any number of Forest cards", false)? {
        return Ok(()); // Opposition Agent
    }
    let found: Vec<CardId> = forests.into_iter().filter(|&c| take_found(g, p, c)).collect();
    shuffle_library(g, p);
    crate::engine::turn::lands_put_in(g, p, &found, crate::engine::turn::PutIn::TAPPED)
}

pub const NISSA_ULT: WalkerAb =
    WalkerAb { delta: -8, label: "emblem and Forests", val: |_, _, _| Some(8.0), eff: nissa_ult };

/// Tezzeret the Seeker -5: your artifacts become 5/5 creatures (Python sets `p.tezz_turn`, which nothing reads, so
/// they stay creatures)
fn tezz_ult(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    for mut m in artifact_perms(g, p).collect::<Vec<_>>() {
        if !g.player(p).perms.contains(&m) {
            // an artifact land: a creature stands in for it, as for any land that becomes one (`lands::animate`)
            m = crate::impls::lands::animate(g, p, m, 5, 5, &[], false);
            g.perm_mut(m).ttypes.push("artifact");
        }
        let x = g.perm_mut(m);
        x.data.set(DataKey::Anim, Val::Bool(true));
        (x.pow, x.tgh) = (5, 5);
        x.sick = false;
    }
    Ok(())
}

/// For t5's walker list.
pub const TEZZ_ULT: WalkerAb = WalkerAb {
    delta: -5,
    label: "artifacts become 5/5",
    val: |g, p, src| {
        let n = artifact_perms(g, p).filter(|&m| !g.is_creature(m)).count();
        (g.perm(src).loyalty.unwrap_or(0) >= 5).then(|| 1.5 * n as f64)
    },
    eff: tezz_ult,
};

/// Jace, Wielder of Mysteries -8: draw seven; an empty library wins
fn jwom_ult(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    draw(g, p, 7, false)?;
    if g.player(p).library.is_empty() {
        crate::ai::win(g, p, "Jace", None)?;
    }
    Ok(())
}

/// For t5's walker list.
pub const JWOM_ULT: WalkerAb = WalkerAb {
    delta: -8,
    label: "draw seven",
    val: |g, p, _| Some(if g.player(p).library.len() <= 7 { 12.0 } else { 4.0 }),
    eff: jwom_ult,
};

/// Oko +1, exact (rules replaces t3's vanilla 3/3): the best opposing creature becomes a 3/3 Elk with no abilities
pub(crate) fn oko_elk_target(g: &Game, p: PlayerId, src: PermId) -> Option<PermId> {
    best_opp_creature(g, p, |g, m| {
        super::common::may_be_targeted(g, p, src, m) && crate::engine::ward::pays_all(g, p, &[m])
    })
}

fn oko_elk_val(g: &Game, p: PlayerId, src: PermId) -> Option<f64> {
    let t = oko_elk_target(g, p, src)?;
    (pval(g, t) >= 4.0).then(|| pval(g, t) - 2.0)
}

fn oko_elk_exact(g: &mut Game, p: PlayerId, src: PermId) -> Res {
    let ts = super::common::aimed_perms(g, p, |g| oko_elk_target(g, p, src).into_iter().collect());
    crate::engine::damage::targeted(g, p, &ts, |g| {
        for &t in &ts {
            transform_away(g, t, "elk")?;
        }
        Ok(())
    })
}

pub const OKO_ELK: WalkerAb =
    WalkerAb { delta: 1, label: "Elk an opposing creature", val: oko_elk_val, eff: oko_elk_exact };

fn oko_steal_target(g: &Game, p: PlayerId, src: PermId) -> Option<PermId> {
    best_opp_creature(g, p, |g, m| {
        epow(g, m) <= 3 && super::common::may_be_targeted(g, p, src, m) && crate::engine::ward::pays_all(g, p, &[m])
    })
}

/// Oko -5: exchange a spare creature (or Food) for their best creature with power 3 or less (targeted: it can be
/// answered)
fn oko_exchange(g: &mut Game, p: PlayerId, src: PermId) -> Res {
    let mine: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            !x.phased && ((x.token && x.ttypes.contains(&"food")) || (g.is_creature(m) && pval(g, m) < 2.0))
        })
        .collect();
    let Some(t) = oko_steal_target(g, p, src) else { return Ok(()) };
    crate::engine::damage::targeted(g, p, &[t], |g| {
        let q = g.perm(t).owner;
        let cd = g.perm(src).cd;
        if crate::ai::protect_response(g, q, t, "steal", Some(p), cd)? || !controls(g, q, t) {
            return Ok(());
        }
        crate::impls::kr_weaponry::control_changed(g, t);
        g.player_mut(q).perms.retain(|&x| x != t);
        g.perm_mut(t).owner = p;
        g.player_mut(p).perms.push(t);
        g.perm_mut(t).sick = true;
        if let Some(&x) = mine.first() {
            crate::impls::kr_weaponry::control_changed(g, x);
            g.player_mut(p).perms.retain(|&y| y != x);
            g.perm_mut(x).owner = q;
            g.player_mut(q).perms.push(x);
        }
        g.bf_ver += 1;
        crate::glog!(g, "    Oko exchanges control: {} takes {}", pname(g, p), g.perm(t).name);
        Ok(())
    })
}

pub const OKO_ULT: WalkerAb = WalkerAb {
    delta: -5,
    label: "exchange control",
    val: |g, p, src| {
        let t = oko_steal_target(g, p, src)?;
        (pval(g, t) >= 5.0).then(|| pval(g, t) - 1.0)
    },
    eff: oko_exchange,
};

/// Dovin, Hand of Control -1: damage to and from their best creature is prevented until your next turn
fn dovin_minus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    if let Some(t) = best_opp_creature(g, p, |_, _| true) {
        let turns = g.player(p).turns as i64;
        g.perm_mut(t).data.set(DataKey::Dovin, Val::List(vec![Val::Player(p), Val::Int(turns)]));
        crate::glog!(
            g,
            "    Dovin: damage to and from {} is prevented until {}'s next turn",
            g.perm(t).name,
            pname(g, p)
        );
    }
    Ok(())
}

static DOVIN: [WalkerAb; 1] = [WalkerAb {
    delta: -1,
    label: "prevent damage to and from a creature",
    val: |g, p, _| {
        let t = best_opp_creature(g, p, |_, _| true)?;
        (pval(g, t) >= 4.0).then(|| pval(g, t) - 2.5)
    },
    eff: dovin_minus,
}];

/// Dovin: opponents' artifact, instant and sorcery spells cost {1} more (common._tax_spell)
fn dovin_tax(g: &Game, src: Src, caster: PlayerId, c: CardId) -> i32 {
    let d = g.db.get(c);
    if caster == g.perm(src).owner {
        return 0;
    }
    (d.types.has(Types::ARTIFACT) || d.instant || d.sorcery) as i32
}

// ================================================================== more single-card clauses
/// rules._freeze: Frost Titan taps a permanent; it doesn't untap during its controller's next untap step. The AI takes a
/// creature or artifact of an opponent's as the ability resolves; a person names any permanent as it goes on the stack
fn freeze(g: &mut Game, src: PermId) -> Res {
    let o = g.perm(src).owner;
    let cols = crate::engine::values::colors_of(g, src);
    let named = if crate::human::is_human(g, o) {
        let cands = crate::human::cards::any_target(g, o, cols, &|_| true);
        let prompt = "Frost Titan: tap which permanent? (it doesn't untap next time)";
        let Some(t) = crate::human::cards::pick_perm(g, o, "target", prompt, &cands, None)? else { return Ok(()) };
        Some(t)
    } else {
        None
    };
    if !trigger_window(g, o, Some(src), "tap a permanent", None)? {
        return Ok(());
    }
    let target = match named {
        Some(t) => Some(t).filter(|&t| g.perm(t).on_bf && crate::engine::values::may_target(g, o, cols, t)),
        None => best_opp_nonland(g, o, |g, m| g.is_creature(m) || card_is(g, m, Types::ARTIFACT)),
    };
    let Some(t) = target else { return Ok(()) };
    g.perm_mut(t).tapped = true;
    g.perm_mut(t).data.set(DataKey::Frozen, Val::Int(1));
    crate::glog!(g, "    Frost Titan taps {} (it doesn't untap next turn)", g.perm(t).name);
    Ok(())
}

fn frost(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        freeze(g, src)?;
    }
    Ok(())
}

fn frost_atk(g: &mut Game, src: Src, _p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if atk.contains(&src) {
        freeze(g, src)?;
    }
    Ok(vec![])
}

/// Bloodghast: haste while an opponent has 10 or less life
fn bloodghast(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m == src && g.opps(o).any(|q| g.player(q).life <= 10) {
        g.perm_mut(src).sick = false;
    }
    Ok(())
}

/// Mogg War Marshal: echo {1}{R}; the AI never pays it
fn mwm_echo(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p == g.perm(src).owner && g.perm(src).data.get(DataKey::Echo) != Some(&Val::Str("done")) {
        let ok = trigger_window(g, p, Some(src), "echo: sacrifice it unless you pay", Some(1.0))?;
        g.perm_mut(src).data.set(DataKey::Echo, Val::Str("done"));
        // (the AI never pays: the sacrifice makes a second Goblin; a person is asked)
        if ok && controls(g, p, src) && crate::human::is_human(g, p) {
            let prompt = "Mogg War Marshal: pay echo {1}{R}? (or it is sacrificed)".to_string();
            if crate::human::mana::pay_cost_ask(g, p, 1, "R", "Mogg War Marshal's echo", Some(prompt))?.ok() {
                return Ok(());
            }
        }
        if ok && controls(g, p, src) {
            crate::glog!(g, "    {} doesn't pay echo for Mogg War Marshal", pname(g, p));
            die(g, src, "sac")?;
        }
    }
    Ok(())
}

/// Plaguecrafter: each player sacrifices a creature or planeswalker, or discards a card if they can't
fn plague(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    if !trigger_window(g, o, Some(src), "each player sacrifices a creature or planeswalker", Some(5.0))? {
        return Ok(());
    }
    let alive: Vec<PlayerId> = g.players.iter().filter(|q| q.alive).map(|q| q.id).collect();
    for q in alive {
        let mut cs: Vec<PermId> = g
            .player(q)
            .perms
            .iter()
            .copied()
            .filter(|&x| (g.is_creature(x) || card_is(g, x, Types::PLANESWALKER)) && !g.perm(x).phased)
            .collect();
        if q == o {
            let others: Vec<PermId> = cs.iter().copied().filter(|&x| x != src).collect();
            if !others.is_empty() {
                cs = others;
            }
        }
        if crate::human::is_human(g, q) && !cs.is_empty() {
            crate::human::choices::sacrifice_creature(
                g,
                q,
                &cs,
                "Plaguecrafter: sacrifice a creature or planeswalker",
            )?;
            continue;
        }
        if let Some(x) = min_by(&cs, |x| pval(g, x)) {
            die(g, x, "sac")?;
        } else if !g.player(q).hand.is_empty() {
            discard_worst(g, q, 1)?;
        }
    }
    Ok(())
}

/// Liliana's Triumph: each opponent sacrifices a creature; with a Liliana out, each discards too
fn triumph(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    for q in g.opps(p).collect::<Vec<_>>() {
        let cs = live_creatures(g, q);
        if crate::human::is_human(g, q) && !cs.is_empty() {
            // practice mode: the person picks the creature
            crate::human::choices::sacrifice_creature(g, q, &cs, "Liliana's Triumph: sacrifice a creature")?;
        } else if let Some(x) = min_by(&cs, |x| pval(g, x)) {
            die(g, x, "sac")?;
        }
    }
    if g.player(p).perms.iter().any(|&m| g.perm(m).cd.is_some() && name_of(g, m).contains("Liliana")) {
        for q in g.opps(p).collect::<Vec<_>>() {
            if !g.player(q).hand.is_empty() {
                discard_worst(g, q, 1)?;
            }
        }
    }
    Ok("gy")
}

/// Painful Quandary: each opponent's spell: they discard a junk card (or any card when low on life), else lose 5
fn quandary(g: &mut Game, src: Src, caster: PlayerId, _c: CardId) -> Res {
    let o = g.perm(src).owner;
    if caster == o {
        return Ok(());
    }
    let name = format!("{} discards or loses 5 life", pname(g, caster));
    if !trigger_window(g, o, Some(src), &name, None)? {
        return Ok(());
    }
    if crate::human::is_human(g, caster) {
        // practice mode: the person decides whether to discard a card or lose 5 life, and which card
        if !g.player(caster).hand.is_empty()
            && crate::human::choices::yes_no(
                g,
                caster,
                "Painful Quandary: discard a card? (otherwise you lose 5 life)",
            )?
        {
            return crate::human::choices::discard(g, caster, 1, "Painful Quandary: discard a card");
        }
        return lose_life(g, caster, 5, Some(o), "triggers", Some(false));
    }
    let junk: Vec<CardId> =
        g.player(caster).hand.iter().copied().filter(|&x| card_worth(g, caster, x, false) < 30.0).collect();
    let life = g.player(caster).life;
    if !junk.is_empty() && life > 10 {
        let x = min_by(&junk, |x| card_worth(g, caster, x, false)).unwrap();
        discard_cards(g, caster, &[x])
    } else if !g.player(caster).hand.is_empty() && life <= 10 {
        discard_worst(g, caster, 1)
    } else {
        lose_life(g, caster, 5, Some(o), "triggers", Some(false)) // life loss
    }
}

/// Sticky Fingers: draw when the enchanted creature dies
fn sticky_dies(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    let o = g.perm(src).owner;
    if g.perm(src).attached == Some(m) && trigger_window(g, o, Some(src), "draw a card", None)? {
        draw(g, o, 1, false)?;
    }
    Ok(())
}

/// Reckless Fireweaver: each artifact (cast or token) entering under your control deals 1 to each opponent
fn fireweaver(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if g.perm(m).owner == o
        && m != src
        && card_is(g, m, Types::ARTIFACT)
        && trigger_window(g, o, Some(src), "1 damage to each opponent", None)?
    {
        for q in g.opps(o).collect::<Vec<_>>() {
            lose_life(g, q, 1, Some(o), "triggers", None)?;
        }
    }
    Ok(())
}

/// Legion Loyalist: battalion: attackers gain first strike and trample and can't be blocked by tokens
fn loyalist(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if atk.contains(&src)
        && atk.len() >= 3
        && trigger_window(g, p, Some(src), "attackers gain first strike and trample", None)?
    {
        for &m in atk {
            eot_kw(g, m, "first strike");
            eot_kw(g, m, "trample");
        }
        g.player_mut(p).loyalist_turn = Some(g.turn_stamp());
    }
    Ok(vec![])
}

/// Moraug: creatures +1/+0 for each time they attacked this turn
fn moraug(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if p != g.perm(src).owner {
        return Ok(vec![]);
    }
    let st = g.turn_stamp();
    for &m in atk {
        let n = match g.perm(m).data.get(DataKey::Attacks) {
            Some(Val::List(v)) if v.first() == Some(&Val::Stamp(st)) => v.get(1).map_or(0, Val::int) + 1,
            _ => 1,
        };
        g.perm_mut(m).data.set(DataKey::Attacks, Val::List(vec![Val::Stamp(st), Val::Int(n)]));
        eot(g, m, 1, 0);
    }
    Ok(vec![])
}

/// Everflowing Chalice: multikicker {2} (as many kicks as the mana allows, up to three); taps for one per kick
fn chalice(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || !castable(g, p, c, "hand") {
        return Ok(vec![]);
    }
    let k = (crate::ai::brain::max_x(g, p, c, 2, false) as u32).min(3); // `cost_of_x`: {2} a kick, in the generic cost
    if k < 1 {
        return Ok(vec![]);
    }
    let u = if g.player(p).turns <= 6 { 3.0 + k as f64 } else { 1.0 + k as f64 };
    Ok(vec![Opt {
        utility: u,
        label: format!("Everflowing Chalice x{k}"),
        act: Some(Action::Plan { f: chalice_go, arg: pack(c.0 as u32, k) }),
    }])
}

pub(crate) fn chalice_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, k) = unpack(arg);
    let c = CardId(c as u16);
    if !g.player(p).hand.contains(&c) || !crate::ai::brain::pay_x(g, p, c, k as i32, 2, false)? {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    crate::glog!(g, "  {} casts Everflowing Chalice kicked {} times", pname(g, p), k);
    let pl = g.player_mut(p);
    pl.cast_names.insert(c); // the card report counts it as cast (it read "never cast: untagged")
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    let Some((who, _)) = cast_window(g, p, c, "hand", Ctx::default(), 2.0, vec![])? else { return Ok(true) };
    let m = enter(g, who, c, Enter { was_cast: true, orig: (who != p).then_some(p), ..Enter::default() })?;
    g.perm_mut(m).data.set(DataKey::Kicks, Val::Int(k as i64));
    Ok(true)
}

fn chalice_mana(g: &Game, _p: PlayerId, m: PermId) -> u32 {
    g.perm(m).data.int(DataKey::Kicks).max(0) as u32
}

fn no_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    0
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, "Jaspera Sentinel")?;
    c.dyn_mana_perm = Some(drum);
    c.on_tap_perm = Some(drum_tap);
    r.card(db, "Lotus Petal")?.on_tap_perm = Some(petal_sac);
    let c = r.card(db, "Council's Judgment")?;
    c.resolve = Some(judgment);
    c.prio = Some(judgment_prio);
    let c = r.card(db, "Fact or Fiction")?;
    c.resolve = Some(fof);
    c.prio = Some(fof_prio);
    r.card(db, "Boros Charm")?.hand_options = Some(boros_charm);
    r.card(db, "Nature's Claim")?.resolve = Some(natures_claim);
    let c = r.card(db, "Tithe Taker")?;
    c.self_dies = Some(tithe_afterlife);
    at_once(c, Event::SelfDies, false);
    let c = r.card(db, "Brimaz, King of Oreskos")?;
    c.blocks = Some(brimaz_block);
    at_once(c, Event::Blocks, false);
    r.card(db, "Allosaurus Shepherd")?.uncounterable = Some(shepherd);
    r.card(db, VEIL)?.resolve = Some(veil_resolve);
    let c = r.card(db, "Mirkwood Bats")?;
    c.token_created = Some(bats_make);
    at_once(c, Event::TokenCreated, false);
    let c = r.card(db, "Bloodchief's Thirst")?;
    c.resolve = Some(thirst);
    c.self_cast = Some(thirst_cast);
    // mana sources
    r.card(db, "Mox Amber")?.dyn_mana_perm = Some(moxamber);
    r.card(db, "Mox Opal")?.dyn_mana_perm = Some(moxopal);
    let c = r.card(db, "Springleaf Drum")?;
    c.dyn_mana_perm = Some(drum);
    c.on_tap_perm = Some(drum_tap);
    r.card(db, "Sanctum Weaver")?.dyn_mana_perm = Some(sanctum_weaver);
    let c = r.card(db, "Goldspan Dragon")?;
    c.attack = Some(goldspan_atk);
    c.treasure_bonus = Some(goldspan_bonus);
    let c = r.card(db, "Mystic Remora")?;
    c.cast = Some(remora);
    c.upkeep = Some(remora_age);
    // Dovin
    super::common::walker(r, db, "Dovin, Hand of Control", &DOVIN)?;
    r.card(db, "Dovin, Hand of Control")?.cost = Some(dovin_tax);
    // single-card clauses
    let c = r.card(db, "Frost Titan")?;
    c.etb = Some(frost);
    c.attack = Some(frost_atk);
    let c = r.card(db, "Bloodghast")?;
    c.etb = Some(bloodghast);
    at_once(c, Event::Etb, true);
    r.card(db, "Mogg War Marshal")?.upkeep = Some(mwm_echo);
    r.card(db, "Plaguecrafter")?.etb = Some(plague);
    r.card(db, "Liliana's Triumph")?.resolve = Some(triumph);
    r.card(db, "Painful Quandary")?.cast = Some(quandary);
    r.card(db, "Sticky Fingers")?.dies = Some(sticky_dies);
    r.card(db, "Reckless Fireweaver")?.etb = Some(fireweaver);
    r.card(db, "Legion Loyalist")?.attack = Some(loyalist);
    let c = r.card(db, "Moraug, Fury of Akoum")?;
    c.attack = Some(moraug);
    at_once(c, Event::Attack, true);
    let c = r.card(db, "Everflowing Chalice")?;
    c.hand_options = Some(chalice);
    c.dyn_mana_perm = Some(chalice_mana);
    c.prio = Some(no_prio);
    Ok(())
}
