//! Python's `cards/impl/rules2.py`: the last approximated clauses of pool cards (forced attacks, crew, blocking
//! restrictions and taxes, ward from Auras, graveyard triggers, and the remaining activated abilities).
//!
//! Grist's and Freyalise's first loyalty abilities (`grist_plus`, `freyalise_plus`) replace t3's in Python: t3.rs
//! lists them.

use super::partials::{
    ability_window_card, at_once, auras_on, best_opp_creature, best_opp_nonland, eot_kw, exile_fodder, first_max,
    first_min, name_of, on, pack, remove_card, unpack,
};
use super::t3::{ability, card_is, plan};
use crate::cards::{CardDb, Colors, Types};
use crate::engine::cast::{castable, record_cast};
use crate::engine::choice::{self, Modes, Slot, Spec, Tgt, TrigChoice};
use crate::engine::cost::Cost;
use crate::engine::hooks::fire_trigger;
use crate::engine::life::{gain, lose_life};
use crate::engine::mana::{
    Source, Unit, can_pay, can_pay_price, can_pay_spell, cost_of, pay, pay_price, total_mana,
    total_mana_spell,
};
use crate::engine::removal::apply_removal;
use crate::engine::repl;
use crate::engine::stack::cast_window;
use crate::engine::stack::{ability_window, target_window, trigger_window};
use crate::engine::tutors::{card_worth, shuffle_library, tutor};
use crate::engine::values::{
    artifact_perms, artifact_tokens, colors_of, epow, etgh, has_type, protected_from, pval, untargetable,
};
use crate::engine::zones::take_found;
use crate::engine::zones::{
    Enter, Tokens, bounce, die, draw, enter, enter_token_copy, exile_perm, land_ramp, leave, make_artifact_tokens,
    make_tokens, max_by, min_by, searchable,
};
use crate::flow::Res;
use crate::hooks::{Action, Call, Event, Opt, Registry, Sacrificed, Src};
use crate::human::mana::may_pay;
use crate::ids::{CardId, PermId, PlayerId};
use crate::pysum::PySum;
use crate::satsum::SatSum;
use crate::state::{Ctx, DataKey, Game, StackKind, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

fn pname(g: &Game, p: PlayerId) -> Sym {
    g.player(p).name
}

fn turn_now(g: &Game) -> Val {
    Val::Stamp(g.turn_stamp())
}

// ================================================================== forced attacks
/// rules2.forced_attackers: Goblin Rabblemaster: other Goblins you control attack each combat if able; Legion Warboss
/// / Rabblemaster tokens made this turn attack if able
pub fn forced_attackers(g: &mut Game, p: PlayerId, xs: Vec<PermId>, cand0: &[PermId]) -> Res<Vec<PermId>> {
    let rabble = g.player(p).perms.iter().any(|&m| !g.perm(m).phased && name_of(g, m) == "Goblin Rabblemaster");
    let now = turn_now(g);
    let mut out = xs;
    for &m in cand0 {
        if out.contains(&m) || g.perm(m).tapped || !g.is_creature(m) {
            continue;
        }
        if (rabble && has_type(g, m, "goblin") && name_of(g, m) != "Goblin Rabblemaster")
            || g.perm(m).data.get(DataKey::MustAttack) == Some(&now)
        {
            out.push(m);
        }
    }
    Ok(out)
}

/// Goblin Rabblemaster / Legion Warboss: a hasty 1/1 Goblin each turn (at your upkeep) that must attack this turn
/// (replaces t1's upkeep hook)
fn goblin_maker(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if g.perm(src).owner == p
        && g.active == Some(p)
        && trigger_window(g, p, Some(src), "create a hasty 1/1 Goblin", None)?
    {
        let spec =
            Tokens { color: Some(Colors::from_letters("R")), types: vec!["goblin"], sick: false, ..Tokens::new(1, 1) };
        let now = turn_now(g);
        for m in make_tokens(g, p, spec)? {
            g.perm_mut(m).data.set(DataKey::MustAttack, now.clone());
        }
    }
    Ok(())
}

// ================================================================== crew
/// rules2.uncrew: vehicles crewed on an earlier turn stop being creatures
pub fn uncrew(g: &mut Game, p: PlayerId) {
    let now = turn_now(g);
    for m in g.player(p).perms.clone() {
        let d = &mut g.perm_mut(m).data;
        if d.truthy(DataKey::Crewed) && d.get(DataKey::Crewed) != Some(&now) {
            d.set(DataKey::Anim, Val::Bool(false));
            d.set(DataKey::Crewed, Val::None);
        }
    }
}

// ================================================================== Shadowspear
/// {1}: opponents' permanents lose hexproof and indestructible until end of turn (before removal or combat)
fn shadowspear(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || post.is_none() || !can_pay(g, p, 1, "", false) || g.spear == Some(g.turn_stamp()) {
        return Ok(vec![]);
    }
    let prot: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| {
            !g.perm(m).phased
                && (crate::dsl::has_kw(g, m, "hexproof") || crate::dsl::has_kw(g, m, "indestructible"))
                && pval(g, m) >= 5.0
        })
        .collect();
    let removal = g.player(p).hand.iter().any(|&c| {
        let d = g.db.get(c);
        d.tags.has(Tag::Rem) && can_pay(g, p, d.generic + 1, &d.pips, false)
    });
    if prot.is_empty() || !removal {
        return Ok(vec![]);
    }
    let best = max_by(&prot, |m| pval(g, m)).unwrap();
    Ok(vec![Opt {
        utility: 1.5 + pval(g, best) / 3.0,
        label: "Shadowspear".into(),
        act: Some(Action::Ability { src, f: spear_go, arg: 0 }),
    }])
}

fn spear_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !can_pay(g, p, 1, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 1, "", false)?.ok() {
        return Ok(false);
    }
    crate::glog!(g, "  {} activates Shadowspear", pname(g, p));
    if ability_window(g, p, Some(src), "opponents lose hexproof and indestructible", None, None)? {
        g.spear = Some(g.turn_stamp());
    }
    Ok(true)
}

// ================================================================== blocking rules
/// rules2.annex_life: Norn's Annex: {W/P} per attacker: pay W, or 2 life
pub fn annex_life(g: &mut Game, p: PlayerId, d: PlayerId, xs: Vec<PermId>) -> Res<Vec<PermId>> {
    if !g.player(d).perms.iter().any(|&m| !g.perm(m).phased && name_of(g, m) == "Norn's Annex") {
        return Ok(xs);
    }
    let mut out = vec![];
    for m in xs {
        if crate::human::is_human(g, p) {
            let mut labels = vec![];
            if crate::human::mana::can_tap_to_pay(g, p, 0, "W") {
                labels.push("pay {W}".to_string());
            }
            if crate::engine::mana::can_pay_life(g, p, 2) {
                labels.push("pay 2 life".to_string());
            }
            let prompt = format!("Norn's Annex: attacking with {} costs {{W/P}}", g.perm(m).name);
            match crate::human::choices::choose(g, p, "choose", &prompt, &labels, Some("don't attack with it"), None)? {
                Some(k) if labels[k] == "pay {W}" => {
                    if crate::human::mana::pay_cost_ask(g, p, 0, "W", "Norn's Annex", None)?.ok() {
                        out.push(m);
                    }
                }
                Some(_) => {
                    lose_life(g, p, 2, Some(p), "other", None)?;
                    out.push(m);
                }
                None => {}
            }
            continue;
        }
        if can_pay(g, p, 0, "W", false) && pay(g, p, 0, "W", false)?.ok() {
            out.push(m);
        } else if g.player(p).life > 12 {
            lose_life(g, p, 2, Some(p), "other", None)?;
            out.push(m);
        }
    }
    Ok(out)
}

/// rules2.aura_ward: ward {2} from Sheltered by Ghosts
pub fn aura_ward(g: &Game, m: PermId) -> u32 {
    if g.auras.is_empty() {
        return 0;
    }
    2 * auras_on(g, m)
        .iter()
        .filter(|&&a| name_of(g, a) == "Sheltered by Ghosts" && crate::engine::chars::grants_after_loss(g, a, m))
        .count() as u32
}

// ================================================================== Glimpse of Nature, Chatterfang
/// rules2.glimpse_draw: Glimpse of Nature: each creature spell you cast this turn draws a card. (Python keeps the
/// turn in `p.glimpse`; here `glimpse` is the flag the engine checks and `glimpse_turn` the turn.)
pub fn glimpse_draw(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    if g.db.get(c).creature && g.player(p).glimpse_turn == Some(g.turn_stamp()) {
        draw(g, p, 1, false)?;
    }
    Ok(())
}

/// rules2.chatterfang_squirrels: Chatterfang makes that many 1/1 Squirrels whenever p makes tokens
pub fn chatterfang_squirrels(g: &mut Game, p: PlayerId, n: i32) -> Res {
    if n > 0 && g.player(p).perms.iter().any(|&m| !g.perm(m).phased && name_of(g, m) == "Chatterfang, Squirrel General")
    {
        g.no_fang = true;
        let spec =
            Tokens { color: Some(Colors::from_letters("G")), types: vec!["squirrel"], ..Tokens::new(n as u32, 1) };
        let r = make_tokens(g, p, spec);
        g.no_fang = false;
        r?;
    }
    Ok(())
}

// ================================================================== Legion's Landing
/// Adanto, the First Fort (Legion's Landing transformed: t1's attack trigger, when you attack with three or more
/// creatures): {2}{W}, {T}: a 1/1 lifelink Vampire (at end of turn).
/// Fix (Rust only): Python registers this on "Legion's Landing // Adanto, the First Fort", which is never a land, and
/// reads `p.adanto`, which nothing sets, so the flipped land never made a token. It is registered on the land Legion's
/// Landing becomes (t1.ADANTO), without the `p.adanto` check.
fn adanto(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some() || g.perm(l).tapped || !super::lands::can_pay_without(g, p, l, 2, "W") {
        return Ok(vec![]);
    }
    Ok(vec![plan(1.2, "Adanto token".into(), adanto_go, l.0 as i64)])
}

fn adanto_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    if !g.player(p).lands.contains(&l) || g.perm(l).tapped || !super::lands::pay_without(g, p, l, 2, "W")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    let cd = g.perm(l).card();
    if crate::engine::stack::ability_window_card(g, p, cd, "a 1/1 lifelink Vampire", None, None)? {
        let spec = Tokens {
            lifelink: true,
            color: Some(Colors::from_letters("W")),
            types: vec!["vampire"],
            ..Tokens::new(1, 1)
        };
        make_tokens(g, p, spec)?;
    }
    Ok(true)
}

// ================================================================== Hullbreaker Horror: bounce a spell
/// "Whenever you cast a spell, choose up to one: return target spell you don't control to its owner's hand; or return
/// target nonland permanent to its owner's hand." A person picks either mode (their own permanents included) or none;
/// the AI takes an important opposing spell, else the best opposing nonland permanent worth 3 or more.
fn hullbreaker_cast(g: &mut Game, src: Src, caster: PlayerId, _c: CardId) -> Res {
    let o = g.perm(src).owner;
    if caster != o {
        return Ok(());
    }
    let spell = |g: &Game, id: u32| {
        g.stack.iter().any(|it| it.id == id && it.kind == StackKind::Spell && it.controller != o && !it.countered)
    };
    let spells =
        |g: &Game| -> Vec<Tgt> { g.stack.iter().filter(|it| spell(g, it.id)).map(|it| Tgt::Item(it.id)).collect() };
    let spell_legal = |g: &Game, t: Tgt| matches!(t, Tgt::Item(id) if spell(g, id));
    let nonland = |g: &Game, x: PermId| !crate::impls::common::is_land_object(g, x);
    let perms = |g: &Game| choice::perms_where(g, o, Some(src), &nonland);
    let perm_legal = |g: &Game, t: Tgt| matches!(t, Tgt::Perm(x) if choice::perm_legal(g, o, Some(src), x, &nonland));
    let slots = [
        Slot::one("Hullbreaker Horror: return which spell to its owner's hand?", &spells, &spell_legal).in_mode(0),
        Slot::one("Hullbreaker Horror: return which nonland permanent?", &perms, &perm_legal).in_mode(1),
    ];
    let modes = Modes {
        labels: &[
            "Return target spell you don't control to its owner's hand",
            "Return target nonland permanent to its owner's hand",
        ],
        min: 0,
        max: 1,
        each: "",
    };
    // (no mode is `Some` with no mode: a forced choice would bounce something the AI wants to keep)
    let ai = |g: &Game| {
        let line = g
            .line_trial
            .or_else(|| g.player(o).combo_turn.filter(|(turn, _)| *turn == g.player(o).turns).map(|(_, line)| line));
        if line.is_some_and(|line| line.starts_with("Hullbreaker Horror")) {
            if let Some(t) = crate::impls::line_check::horror_spheres(g)
                .into_iter()
                .find(|&t| choice::perm_legal(g, o, Some(src), t, &nonland))
            {
                return Some(TrigChoice::with_modes(0b10).and(1, Tgt::Perm(t)));
            }
        }
        let item = g.stack.iter().filter(|it| spell(g, it.id) && it.imp >= 6.0).max_by(|a, b| a.imp.total_cmp(&b.imp));
        if let Some(it) = item {
            return Some(TrigChoice::with_modes(0b01).and(0, Tgt::Item(it.id)));
        }
        let t = best_opp_nonland(g, o, |_, _| true).filter(|&t| pval(g, t) >= 3.0);
        Some(t.map_or_else(TrigChoice::none, |t| TrigChoice::with_modes(0b10).and(1, Tgt::Perm(t))))
    };
    let name = "return a spell or a nonland permanent";
    let Some(ch) = target_window(g, o, Some(src), name, Some(5.0), &Spec::modal(modes, &slots), &ai)? else {
        return Ok(());
    };
    if let Some(Tgt::Item(id)) = ch.slot(0).next() {
        // returned, not countered (a spell that can't be countered goes back too)
        if let Some(cd) = g.perm(src).cd {
            crate::engine::stack::resolve_counter(g, o, cd, id)?;
        }
        return Ok(());
    }
    if let Some(t) = ch.perm(1)
        && (g.perm(t).owner == o || crate::engine::ward::pay_ward(g, o, t)?)
    {
        crate::glog!(g, "    Hullbreaker Horror returns {} to its owner's hand", g.perm(t).name);
        bounce(g, t)?;
    }
    Ok(())
}

/// rules2.hullbreaker_counter: q controls Hullbreaker Horror and holds a cheap instant: q casts it, and the Horror's
/// trigger returns c (the spell on the stack) to its owner's hand. True when c was returned: the caller marks it.
pub fn hullbreaker_counter(g: &mut Game, q: PlayerId, c: CardId) -> Res<bool> {
    if crate::human::is_human(g, q)
        || !g.player(q).perms.iter().any(|&m| !g.perm(m).phased && name_of(g, m) == "Hullbreaker Horror")
    {
        return Ok(false);
    }
    let Some(id) = g.stack.iter().rev().find(|it| it.card == Some(c) && !it.countered).map(|it| it.id) else {
        return Ok(false);
    };
    let mut inst: Vec<CardId> = g
        .player(q)
        .hand
        .iter()
        .copied()
        .filter(|&x| {
            let d = g.db.get(x);
            let (gn, pips) = cost_of(g, q, x).parts();
            d.instant && !d.tag(Tag::Ctr) && can_pay_price(g, q, x, gn, &pips, false) && castable(g, q, x, "hand")
        })
        .collect();
    while let Some(x) = first_min(&inst, |x| (g.db.get(x).cmc, card_worth(g, q, x, false))) {
        inst.retain(|&y| y != x);
        let d = g.db.get(x);
        let cast = if d.tags.has(Tag::Rem) {
            // spot removal is cast at the opponents' creatures and permanents it can reach
            let (rem, tgt) = (d.tags.str(Tag::Rem).unwrap_or("destroy"), d.tags.str(Tag::Tgt).unwrap_or("c"));
            let tg = crate::engine::removal::legal_targets(g, q, rem, tgt, d.tags.has(Tag::Mv4), Some(x));
            let tg: Vec<PermId> = tg.into_iter().filter(|&m| g.perm(m).owner != q).collect();
            crate::ai::brain::cast_removal(g, q, x, &tg, 0, None)?
        } else {
            crate::ai::brain::do_cast(g, q, x, None)?
        };
        if !cast {
            continue; // nothing to do with this one now
        }
        let Some(it) = g.stack.iter_mut().find(|it| it.id == id) else { return Ok(false) };
        if it.countered {
            it.countered_by = None; // (the caller sends it to the hand itself)
            return Ok(true);
        }
        return Ok(false);
    }
    Ok(false)
}

// ================================================================== Sakura-Tribe Elder: chump, then sacrifice
/// after it blocks, it's sacrificed for a basic land
fn ste_block(
    g: &mut Game,
    src: Src,
    _p: PlayerId,
    _atk: &[PermId],
    d: PlayerId,
    assign: &mut Vec<(PermId, PermId)>,
) -> Res {
    if g.perm(src).owner == d && assign.iter().any(|x| x.1 == src) && on(g, d, src) && g.humans.get(d).is_none() {
        die(g, src, "sac")?;
        land_ramp(g, d, 1, true)?;
        crate::glog!(g, "    {} sacrifices Sakura-Tribe Elder after blocking", pname(g, d));
    }
    Ok(())
}

/// at the end of an opponent's turn: sacrificed for a basic land
fn ste_eot(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).owner != p || post.is_some() {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.5,
        label: "sacrifice Sakura-Tribe Elder".into(),
        act: Some(Action::Ability { src, f: ste_go, arg: 0 }),
    }])
}

fn ste_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !on(g, p, src) {
        return Ok(false);
    }
    die(g, src, "sac")?;
    let cd = g.perm(src).cd.unwrap();
    if ability_window_card(g, p, cd, "search for a basic land")? {
        land_ramp(g, p, 1, true)?;
    }
    Ok(true)
}

// ================================================================== Springbloom Druid, Knight of the White Orchid
const BASICS: [&str; 5] = ["Forest", "Island", "Plains", "Swamp", "Mountain"];

/// on entry: sacrifice a land for two basics tapped
fn springbloom(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m != src || g.player(o).lands.len() < 3 {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "sacrifice a land for two basics", None)? || g.player(o).lands.len() < 3 {
        return Ok(());
    }
    let lands = g.player(o).lands.clone();
    let l = first_min(&lands, |l| (!BASICS.contains(&&*g.db.get(g.perm(l).card()).name), !g.perm(l).tapped)).unwrap();
    crate::engine::turn::remove_land(g, o, l, Some(crate::engine::zones::Zone::Gy));
    land_ramp(g, o, 2, true)
}

/// a Plains onto the battlefield if an opponent has more lands
fn kotwo(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    let behind = |g: &Game| {
        let n = crate::impls::lands::count(g, o);
        g.opps(o).any(|q| crate::impls::lands::count(g, q) > n)
    };
    if behind(g) && crate::engine::stack::may_window(g, o, Some(src), "search for a Plains", None)? && behind(g) {
        let plains = |g: &Game, x: CardId| {
            let d = g.db.get(x);
            d.land && (&*d.name == "Plains" || d.has_subtype("plains"))
        };
        let got = crate::engine::zones::search_cards(g, o, 1, "Search for a Plains card", &plains, &mut |_, cs| {
            cs.iter().copied().take(1).collect()
        })?;
        for x in got {
            crate::engine::turn::land_put_in(g, o, x, Default::default())?;
        }
    }
    Ok(())
}

// ================================================================== sacrifice outlets' own effects
/// rules2._seer: Viscera Seer's and Woe Strider's sacrifice: scry 1 (common.SAC_OUTLET's effect for them)
pub fn seer(g: &mut Game, p: PlayerId, _src: PermId, _m: PermId) -> Res {
    crate::cardcode::scry(g, p, 1, false)
}

/// escape {3}{B}{B}, exile four other cards: returns with two +1/+1 counters
fn woe_escape(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    // the escape cost is the base of the cost pipeline: every tax and reduction applies to it (601.2f)
    let cost = crate::engine::mana::cost_of_alt(g, p, c, 3, "BB");
    if post != Some(false)
        || !can_pay_spell(g, p, c, &cost, false)
        || g.player(p).gy.iter().filter(|&&x| x != c).count() < 4
    {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.6,
        label: "escape Woe Strider".into(),
        act: Some(Action::Plan { f: woe_go, arg: c.0 as i64 }),
    }])
}

fn woe_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let cost = crate::engine::mana::cost_of_alt(g, p, c, 3, "BB");
    if !g.player(p).gy.contains(&c) || !can_pay_spell(g, p, c, &cost, false) {
        return Ok(false);
    }
    if !crate::engine::mana::pay_alternative(g, p, c, 3, "BB", 0)? {
        return Ok(false);
    }
    exile_fodder(g, p, c, 4);
    remove_card(&mut g.player_mut(p).gy, c);
    crate::glog!(g, "  {} escapes Woe Strider", pname(g, p));
    // countered: an escaped spell goes where the counter sends it, the graveyard for an ordinary one (the library for
    // Memory Lapse, the hand for Remand); escape exiles nothing afterwards
    if let Some((who, _)) = crate::engine::stack::cast_window(g, p, c, "escape", Ctx::default(), 3.0, vec![])? {
        enter(g, who, c, Enter { was_cast: true, plus: 2, orig: (who != p).then_some(p), ..Enter::default() })?;
    }
    Ok(true)
}

/// rules2.prot_vs: m has protection from creature `other` (Spirit Mantle / Unquestioned Authority: all creatures;
/// Baneslayer: Demons and Dragons): no damage from it
pub fn prot_vs(g: &Game, m: PermId, other: PermId) -> bool {
    if super::tymna_cards::pro_artifacts_vs(g, m, other) {
        return true; // Apostle's Blessing: protection from artifacts
    }
    if !g.auras.is_empty()
        // Holy Mantle: --- Tiers 1/2 (lightpaws)
        && auras_on(g, m)
            .iter()
            .any(|&a| matches!(name_of(g, a), "Spirit Mantle" | "Unquestioned Authority" | "Holy Mantle"))
    {
        return true;
    }
    if super::rules::dovin_blocked(g, m) || super::rules::dovin_blocked(g, other) {
        return true; // Dovin: no damage to or from it
    }
    if name_of(g, m) == "Yawgmoth, Thran Physician" && has_type(g, other, "human") {
        return true; // protection from Humans
    }
    name_of(g, m) == "Baneslayer Angel" && (has_type(g, other, "demon") || has_type(g, other, "dragon"))
}

/// rules2.prot_unblockable: Baneslayer Angel can't be blocked by Demons and Dragons
pub fn prot_unblockable(g: &Game, b: PermId, a: PermId) -> bool {
    if super::tymna_cards::pro_artifacts_vs(g, a, b) {
        return true; // Apostle's Blessing: artifact creatures can't block it
    }
    if name_of(g, a) == "Yawgmoth, Thran Physician" && has_type(g, b, "human") {
        return true; // protection from Humans: Humans can't block it
    }
    name_of(g, a) == "Baneslayer Angel" && (has_type(g, b, "demon") || has_type(g, b, "dragon"))
}

// ================================================================== helpers
/// rules2.ready_attackers: p's creatures that could attack now
fn ready_attackers(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m) && !x.tapped && !x.phased && !x.noatk && (!x.sick || crate::dsl::has_kw(g, m, "haste"))
        })
        .collect()
}

/// rules2.R_etb (partials.etb_val): what entering again is worth for m's card
fn etb_val(g: &Game, m: PermId) -> f64 {
    let Some(c) = g.perm(m).cd else { return 0.0 };
    let d = g.db.get(c);
    if d.has_dsl() {
        crate::dsl::etb_value(g, c) as f64
    } else if d.tag(Tag::Etb) {
        2.0
    } else {
        0.0
    }
}

/// rules.casts_isc (set by rules2): instants and sorceries p cast this turn
pub fn casts_isc(g: &Game, p: PlayerId) -> i32 {
    match &g.player(p).turn_casts {
        Some((st, cs)) if *st == g.turn_stamp() => {
            cs.iter().filter(|&&c| g.db.get(c).instant || g.db.get(c).sorcery).count() as i32
        }
        _ => 0,
    }
}

/// rules2.devotion: the coloured pips of `col` among p's permanents
pub fn devotion(g: &Game, p: PlayerId, col: char) -> usize {
    devotion_to(g, p, &col.to_string())
}

/// devotion to the colours `cols` together ("RW" for Iroas): a symbol that has two of them counts once
pub fn devotion_to(g: &Game, p: PlayerId, cols: &str) -> usize {
    g.player(p)
        .perms
        .iter()
        .filter(|&&m| !g.perm(m).phased)
        .filter_map(|&m| g.perm(m).cd)
        .map(|c| g.db.get(c).devotion_to(cols))
        .sum::<usize>()
        + crate::impls::t45_heliod_zur::devotion_bonus(g, p) // --- Tiers 4/5 (heliod-zur): Altar of the Pantheon
}

// ================================================================== crew: Esika's Chariot
/// crew 4 (tapped creatures with power 4 or more are kept), before the first combat when the attack is open
fn crew(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner || g.perm(src).tapped {
        return Ok(());
    }
    let mut cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && !g.perm(m).tapped && !g.perm(m).phased && m != src)
        .collect();
    cands.sort_by(|&a, &b| {
        (pval(g, a), -epow(g, a)).partial_cmp(&(pval(g, b), -epow(g, b))).unwrap_or(std::cmp::Ordering::Equal)
    });
    let (mut power, mut pick) = (0, vec![]);
    for m in cands {
        if power >= 4 {
            break;
        }
        if g.perm(m).sick || epow(g, m) < 4 || g.perm(m).token {
            pick.push(m);
            power += epow(g, m);
        }
    }
    if power < 4 || !super::lands::open_attack(g, p, 4, false) {
        return Ok(());
    }
    for m in pick {
        g.perm_mut(m).tapped = true;
        crate::impls::t0_captain::became_tapped(g, m); // Captain America, Living Legend
    }
    let now = turn_now(g);
    let x = g.perm_mut(src);
    x.data.set(DataKey::Anim, Val::Bool(true));
    (x.pow, x.tgh) = (4, 4);
    x.data.set(DataKey::Crewed, now);
    crate::glog!(g, "  {} crews Esika's Chariot", pname(g, p));
    Ok(())
}

/// attacking copies a token
fn chariot_copy(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    let toks = |g: &Game| -> Vec<PermId> {
        g.player(p)
            .perms
            .iter()
            .copied()
            .filter(|&m| g.perm(m).token && g.is_creature(m) && !g.perm(m).phased)
            .collect()
    };
    if atk.contains(&src) && !toks(g).is_empty() && trigger_window(g, p, Some(src), "copy a token", None)? {
        let ts = toks(g);
        if ts.is_empty() {
            return Ok(vec![]); // every token may have left during the response window
        }
        let t = if crate::human::is_human(g, p) {
            let labels: Vec<_> = ts.iter().map(|&m| crate::human::legal::token_name(g, g.perm(m))).collect();
            ts[crate::human::choices::choose_one(g, p, "target", "Esika's Chariot: copy which token?", &labels)?]
        } else {
            max_by(&ts, |m| epow(g, m) as f64).unwrap()
        };
        crate::engine::zones::token_copy_of(g, p, t, &[])?;
    }
    Ok(vec![])
}

/// two 2/2 Cats on entry
fn chariot_cats(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m == src && trigger_window(g, o, Some(src), "create two 2/2 Cats", None)? {
        let spec =
            Tokens { tgh: Some(2), color: Some(Colors::from_letters("G")), types: vec!["cat"], ..Tokens::new(2, 2) };
        make_tokens(g, o, spec)?;
    }
    Ok(())
}

// ================================================================== flash in combat: Embercleave, The Wandering Emperor
/// rules2's Embercleave cost (engine.SELF_COST): {1} less per creature attacking this turn
pub fn embercleave_cost(g: &Game, p: PlayerId) -> i32 {
    let pl = g.player(p);
    if pl.attacking != Some(g.turn_stamp()) {
        return 0;
    }
    -(pl.perms.iter().filter(|&&m| g.is_creature(m) && g.perm(m).tapped && pl.attackers.contains(&m)).count() as i32)
}

/// flash, costs {1} less per attacking creature, attaches on entry: cast after attackers are declared
fn cleave_flash(g: &mut Game, c: CardId, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res {
    let st = g.turn_stamp();
    let pl = g.player_mut(p);
    pl.attacking = Some(st);
    pl.attackers = atk.to_vec();
    if !g.player(p).hand.contains(&c) || !castable(g, p, c, "hand") {
        return Ok(());
    }
    let (gn, pips) = cost_of(g, p, c).parts();
    if !can_pay_price(g, p, c, gn, &pips, false) {
        return Ok(());
    }
    if atk.len() < 2 && atk.iter().map(|&m| epow(g, m)).ssum() < 5 {
        return Ok(());
    }
    // paid while the card is still in hand: its price may depend on that (Tamiyo's emblem)
    if !pay_price(g, p, c, gn, &pips, false)? {
        return Ok(());
    }
    remove_card(&mut g.player_mut(p).hand, c);
    crate::glog!(g, "  {} flashes in Embercleave", pname(g, p));
    let Some((who, _)) = cast_window(g, p, c, "hand", Ctx::default(), 5.0, vec![])? else { return Ok(()) };
    let m = enter(g, who, c, Enter { was_cast: true, orig: (who != p).then_some(p), ..Enter::default() })?;
    let hosts: Vec<PermId> = if who == p {
        atk.to_vec()
    } else {
        g.player(who).perms.iter().copied().filter(|&x| g.is_creature(x) && !g.perm(x).phased).collect()
    };
    if let Some(host) = max_by(&hosts, |a| epow(g, a) as f64) {
        g.perm_mut(m).attached = Some(host);
    }
    Ok(())
}

fn no_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    0
}

/// flashed in during an opponent's attack: -2 exiles the biggest tapped attacker (taken out of the attack)
fn emperor_flash(
    g: &mut Game,
    c: CardId,
    d: PlayerId,
    p: PlayerId,
    atk: &mut Vec<PermId>,
    _assign: &mut Vec<(PermId, PermId)>,
) -> Res {
    if !g.player(d).hand.contains(&c) || !castable(g, d, c, "hand") {
        return Ok(());
    }
    let (gn, pips) = cost_of(g, d, c).parts();
    if !can_pay_price(g, d, c, gn, &pips, false) {
        return Ok(());
    }
    let tapped: Vec<PermId> = atk.iter().copied().filter(|&a| on(g, p, a) && g.perm(a).tapped).collect();
    let Some(t) = max_by(&tapped, |a| pval(g, a)) else { return Ok(()) };
    if pval(g, t) < 4.0 {
        return Ok(());
    }
    if !pay_price(g, d, c, gn, &pips, false)? {
        return Ok(());
    }
    remove_card(&mut g.player_mut(d).hand, c);
    crate::glog!(g, "  {} flashes in The Wandering Emperor", pname(g, d));
    record_cast(g, d, c);
    let Some((who, _)) = cast_window(g, d, c, "hand", Ctx::default(), 5.0, vec![])? else { return Ok(()) };
    if who != d {
        // taken: it enters for them, and its loyalty abilities are theirs to use
        enter(g, who, c, Enter { was_cast: true, orig: Some(d), ..Enter::default() })?;
        return Ok(());
    }
    let m = enter(g, d, c, Enter { was_cast: true, ..Enter::default() })?;
    let st = g.turn_stamp();
    let x = g.perm_mut(m);
    x.loyalty = Some(x.loyalty.unwrap_or(3) - 2);
    x.loyalty_used = Some(st);
    x.data.set(DataKey::LoyaltyN, Val::Int(1));
    if let Some(i) = atk.iter().position(|&a| a == t) {
        atk.remove(i);
    }
    apply_removal(g, Some(d), t, "exile", None)?;
    gain(g, d, 2)
}

// ================================================================== evoke: Solitude
/// the white cards in p's hand other than c (white is the card's colour)
fn white_cards(g: &Game, p: PlayerId, c: CardId) -> Vec<CardId> {
    g.player(p).hand.iter().copied().filter(|&x| x != c && g.db.get(x).colors.has('W')).collect()
}

/// evoking is casting Solitude for an alternative cost: the cast restrictions (Rule of Law, Grand Abolisher,
/// Teferi, Time Raveler, split second ...) apply, and so do the cost increases (Sphere of Resistance, Defense Grid)
fn evoke_allowed(g: &Game, p: PlayerId, c: CardId) -> bool {
    castable(g, p, c, "hand") && crate::engine::altcost::tax_payable(g, p, c)
}

/// could p evoke Solitude c now, taxes aside: a white card to exile and nothing forbidding the cast
pub(crate) fn evoke_ready(g: &Game, p: PlayerId, c: CardId) -> bool {
    !white_cards(g, p, c).is_empty() && castable(g, p, c, "hand")
}

/// evoke by exiling a white card from hand (free, instant speed). A person may evoke whenever they hold a white card
/// and picks it (the enters trigger asks for the target); the AI evokes against the best opposing creature when it
/// is worth at least 6, exiling its least wanted white card
fn solitude_evoke(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if crate::human::is_human(g, p) {
        if white_cards(g, p, c).is_empty() || !evoke_allowed(g, p, c) {
            return Ok(vec![]);
        }
        let label = "evoke Solitude: exile a white card from your hand".to_string();
        return Ok(vec![plan(0.0, label, solitude_pick_go, c.0 as i64)]);
    }
    let (gn, pips) = cost_of(g, p, c).parts();
    if can_pay_price(g, p, c, gn, &pips, false) && post.is_some() {
        return Ok(vec![]);
    }
    let whites = !white_cards(g, p, c).is_empty()
        && evoke_allowed(g, p, c)
        && !crate::engine::cast::ai_wastes_free_cast(g, p, c);
    // a creature whose ward p cannot pay is no target (the exile would be countered and both cards lost)
    // (the cost increase is paid first, so the ward must be payable on top of it)
    let tax = crate::engine::altcost::tax(g, p, c);
    let Some(t) = best_opp_creature(g, p, |g, m| crate::engine::ward::ward_affordable(g, p, m, tax, "")) else {
        return Ok(vec![]);
    };
    if !whites || pval(g, t) < 6.0 {
        return Ok(vec![]);
    }
    Ok(vec![plan(pval(g, t) - 4.0, "evoke Solitude".into(), solitude_go, pack(c.0 as u32, t.0))])
}

fn solitude_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, t) = unpack(arg);
    let (c, t) = (CardId(c as u16), PermId(t));
    if !g.player(p).hand.contains(&c) || !g.perm(t).on_bf {
        return Ok(false);
    }
    let whites = white_cards(g, p, c);
    // the yoshimaru seat keeps the pieces of its lines (Heliod ...) when another white card can pay
    let spare: Vec<CardId> = if g.player(p).key == "yoshimaru" {
        let spare = |x: &CardId| !super::t6_pieces::is_line_piece(g, p, &g.db.get(*x).name);
        whites.iter().copied().filter(spare).collect()
    } else {
        vec![]
    };
    let pool = if spare.is_empty() { &whites } else { &spare };
    let Some(x) = min_by(pool, |x| card_worth(g, p, x, false)) else { return Ok(false) };
    evoke_solitude(g, p, c, x)
}

/// a person's evoke: they pick the white card to exile (backing out does nothing)
fn solitude_pick_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) {
        return Ok(false);
    }
    let whites = white_cards(g, p, c);
    if whites.is_empty() {
        return Ok(false);
    }
    let labels: Vec<String> = whites.iter().map(|&x| crate::human::choices::card_label(g, x)).collect();
    let prompt = "Solitude (evoke): exile which white card from your hand?";
    let Some(k) = crate::human::choices::choose(g, p, "choose", prompt, &labels, Some("cancel"), None)? else {
        return Ok(true); // backed out before anything was paid
    };
    evoke_solitude(g, p, c, whites[k])
}

/// exile white card x from p's hand as the cost and cast Solitude c with it: opponents may counter it; if it enters,
/// the enters trigger (its exile) is followed by the evoke sacrifice
fn evoke_solitude(g: &mut Game, p: PlayerId, c: CardId, x: CardId) -> Res<bool> {
    if !evoke_allowed(g, p, c)
        || crate::engine::cast::ai_wastes_free_cast(g, p, c)
        || !crate::engine::cast::pay_free(g, p, c, "hand")?.ok()
    {
        return Ok(false); // nothing is paid or exiled
    }
    remove_card(&mut g.player_mut(p).hand, x);
    g.player_mut(p).exile.push(x);
    remove_card(&mut g.player_mut(p).hand, c);
    crate::glog!(g, "  {} evokes Solitude (exiling {})", pname(g, p), g.db.get(x).name);
    record_cast(g, p, c);
    let Some((p, _)) = crate::engine::stack::cast_window(g, p, c, "hand", Ctx::default(), 6.0, vec![])? else {
        return Ok(true);
    };
    let m = enter(g, p, c, Enter { was_cast: true, ..Enter::default() })?;
    // the sacrifice is a triggered ability that uses the stack: it can be responded to (a blink in response keeps
    // Solitude: the new object is not sacrificed)
    if on(g, p, m) && trigger_window(g, p, Some(m), "evoke: sacrifice Solitude", None)? && on(g, p, m) {
        die(g, m, "sac")?;
    }
    Ok(true)
}

// ================================================================== dash: Ragavan
fn ragavan_dash(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) || !crate::engine::mana::can_pay_cast(g, p, c, 1, "R") || !castable(g, p, c, "hand") {
        return Ok(vec![]);
    }
    if !super::lands::open_attack(g, p, 2, false) {
        return Ok(vec![]);
    }
    Ok(vec![plan(2.5, "dash Ragavan".into(), ragavan_go, c.0 as i64)])
}

pub(crate) fn ragavan_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !crate::engine::mana::can_pay_cast(g, p, c, 1, "R") {
        return Ok(false);
    }
    if !crate::engine::mana::pay_cast(g, p, c, 1, "R")?.checked() {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    crate::glog!(g, "  {} dashes Ragavan", pname(g, p));
    let Some((p, _)) = crate::engine::stack::cast_window(g, p, c, "hand", Ctx::default(), 3.0, vec![])? else {
        return Ok(true);
    };
    let m = enter(g, p, c, Enter { was_cast: true, ..Enter::default() })?;
    g.perm_mut(m).sick = false;
    g.perm_mut(m).data.set(DataKey::Dash, Val::Bool(true));
    Ok(true)
}

/// combat damage: a Treasure and the defender's top card (its compiled abilities); dash {1}{R}: back to hand at the
/// end step
fn ragavan_back(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p == g.perm(src).owner
        && g.perm(src).data.truthy(DataKey::Dash)
        && on(g, p, src)
        && trigger_window(g, p, Some(src), "return it to hand (dash)", Some(1.0))?
        && on(g, p, src)
    {
        leave(g, src)?;
        let cd = g.perm(src).cd.unwrap();
        g.player_mut(p).hand.push(cd);
    }
    Ok(())
}

// ================================================================== casualty: Ob Nixilis, the Adversary
/// casualty X (a spare creature: a token copy with loyalty X)
fn obnix_casualty(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src || !g.last_cast_etb || g.perm(src).data.truthy(DataKey::Copy) {
        return Ok(());
    }
    let o = g.perm(src).owner;
    let person = crate::human::is_human(g, o);
    let fod: Vec<PermId> = g
        .player(o)
        .perms
        .iter()
        .copied()
        .filter(|&x| {
            g.is_creature(x)
                && x != src
                && (person || (!g.perm(x).is_cmd && (g.perm(x).token || pval(g, x) < 3.0) && epow(g, x) >= 2))
        })
        .collect();
    let x = if person {
        let ask = "Ob Nixilis casualty: sacrifice which creature (X is its power)?";
        crate::human::cards::pick_perm(g, o, "choose", ask, &fod, Some("none"))?
    } else {
        max_by(&fod, |x| epow(g, x) as f64)
    };
    let Some(x) = x else { return Ok(()) };
    let n = epow(g, x);
    die(g, x, "sac")?; // casualty: a cost paid as it's cast
    obnix_copy(g, o, src, n)
}

/// casualty's trigger: copy the spell (a token copy with loyalty X)
fn obnix_copy(g: &mut Game, o: PlayerId, src: PermId, n: i32) -> Res {
    if !trigger_window(g, o, Some(src), &format!("copy it (loyalty {n})"), Some(5.0))? {
        return Ok(());
    }
    let cd = g.perm(src).cd.unwrap();
    if let Some(cp) = enter_token_copy(g, o, cd)? {
        g.perm_mut(cp).loyalty = Some(n);
        g.perm_mut(cp).data.set(DataKey::Copy, Val::Bool(true));
        crate::glog!(g, "    casualty {n}: a token copy of Ob Nixilis with loyalty {n}");
    }
    Ok(())
}

// ================================================================== overload: Winds of Abandon
fn winds_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let opp_value = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| g.is_creature(m))
        .map(|m| pval(g, m))
        .psum();
    if total_mana_spell(g, p, _c, false) >= 6 && opp_value >= 12.0 {
        62
    } else if best_opp_creature(g, p, |_, _| true).is_some() {
        40
    } else {
        0
    }
}

/// exiles an opposing creature (its controller searches a basic), or overloaded for {4}{W}{W} every opposing creature.
/// The AI overloads whenever it can pay the {4}{W}{W}, chosen and paid as it casts (`cardcode::cast_option`)
fn winds(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    if ctx.mode.is_some_and(|m| m == "overload") {
        for q in g.opps(p).collect::<Vec<_>>() {
            let mut n = 0;
            for m in g.player(q).perms.clone() {
                if g.is_creature(m) && !g.perm(m).phased {
                    exile_perm(g, m)?;
                    n += 1;
                }
            }
            land_ramp(g, q, n, true)?;
        }
        return Ok("gy");
    }
    if let Some(t) = ctx.target.or_else(|| best_opp_creature(g, p, |_, _| true)) {
        let q = g.perm(t).owner;
        apply_removal(g, Some(p), t, "exile", Some(c))?;
        land_ramp(g, q, 1, true)?;
    }
    Ok("gy")
}

// ================================================================== level up / adapt / mana tokens
fn joraga_level(g: &Game, m: PermId) -> i64 {
    g.perm(m).data.int(DataKey::Level)
}

/// level up {1}{G}: level 1 taps for GG; level 5 every Elf taps for GG
fn joraga(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner || post != Some(false) {
        return Ok(vec![]);
    }
    let lvl = joraga_level(g, src);
    if lvl >= 5 || !can_pay(g, p, 1, "G", false) {
        return Ok(vec![]);
    }
    if lvl >= 1 && total_mana(g, p, false) < 6 {
        return Ok(vec![]);
    }
    let u = if lvl < 1 { 2.5 } else { 0.6 + 0.3 * super::t1::count_type(g, p, "elf", false) as f64 };
    Ok(vec![ability(u, format!("level up Joraga ({})", lvl + 1), src, joraga_go, 0)])
}

fn joraga_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !can_pay(g, p, 1, "G", false) {
        return Ok(false);
    }
    if !pay(g, p, 1, "G", false)?.ok() {
        return Ok(false);
    }
    if !ability_window(g, p, Some(src), "level up", None, None)? || !on(g, p, src) {
        return Ok(true);
    }
    let lvl = joraga_level(g, src) + 1;
    g.perm_mut(src).data.set(DataKey::Level, Val::Int(lvl));
    Ok(true)
}

fn joraga_mana(g: &Game, _p: PlayerId, m: PermId) -> u32 {
    if joraga_level(g, m) >= 1 { 2 } else { 0 }
}

/// level 5: Elves you control have {T}: add {G}{G}
fn joraga_elves(g: &Game, src: Src, p: PlayerId, units: &[Unit]) -> Vec<Unit> {
    if g.perm(src).owner != p || joraga_level(g, src) < 5 {
        return vec![];
    }
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m)
                && m != src
                && has_type(g, m, "elf")
                && !x.tapped
                && !x.sick
                && !units.iter().any(|u| u.src == Source::Perm(m))
        })
        .map(|m| Unit::free(Source::Perm(m), Colors::from_letters("G"), 2))
        .collect()
}

/// adapt 3 for {3}{G}{G}
fn adapt(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner || post.is_none() || g.perm(src).plus > 0 || !can_pay(g, p, 3, "GG", false) {
        return Ok(vec![]);
    }
    Ok(vec![ability(1.5, "adapt Incubation Druid".into(), src, adapt_go, 0)])
}

fn adapt_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if g.perm(src).plus > 0 || !can_pay(g, p, 3, "GG", false) {
        return Ok(false);
    }
    if !pay(g, p, 3, "GG", false)?.ok() {
        return Ok(false);
    }
    crate::glog!(g, "  {} adapts Incubation Druid", pname(g, p));
    if ability_window(g, p, Some(src), "adapt 3", None, None)? && on(g, p, src) && g.perm(src).plus <= 0 {
        repl::put_plus(g, src, 3);
    }
    Ok(true)
}

/// rules2.mana_token('G'): n 1/1 Elf Druid tokens that tap for {G} (Freyalise's)
fn elf_druids(g: &mut Game, p: PlayerId, n: u32) -> Res {
    let spec = Tokens { color: Some(Colors::from_letters("G")), types: vec!["elf", "druid"], ..Tokens::new(n, 1) };
    for m in make_tokens(g, p, spec)? {
        g.perm_mut(m).data.set(DataKey::Manatok, Val::Str("G"));
    }
    Ok(())
}

/// rules2._freyalise_plus: Freyalise's +2 (it replaces t3's): two Elf Druids that tap for {G}
pub fn freyalise_plus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    elf_druids(g, p, 2)
}

// ================================================================== harmonize, bargain, improvise, transmute, cycling
/// the part of X the mana pays for a harmonize cast, {X}{G}{G}{G}{G}: the most X' for which `harmonize_cost` at X' is
/// payable; the tapped creature's power comes off the generic cost with the other reductions, so X = X' + power (taxes
/// and reductions are summed first and the generic cost is floored once, 601.2f). None when even X' = 0 can't be paid.
/// `max_x` at the printed {G}{G} bounds X' from above: with X' the alternative cost never costs less than the printed one
fn harmonize_x(g: &Game, p: PlayerId, c: CardId) -> Option<i32> {
    let ok = |x: i32| {
        let (gn, pips) = harmonize_cost(g, p, c, x).parts();
        can_pay_price(g, p, c, gn, &pips, false)
    };
    (0..=crate::ai::brain::max_x(g, p, c, 1, false)).rev().find(|&x| ok(x))
}

/// what harmonize costs at X = x (the part the mana pays): {X}{G}{G}{G}{G} through the cost pipeline with the alternative
/// cost's own four symbols, so the Trinisphere minimum counts them and not the printed {G}{G}. The printed generic part
/// is 0, as the alternative cost's is
fn harmonize_cost(g: &Game, p: PlayerId, c: CardId, x: i32) -> Cost {
    crate::engine::mana::cost_of_with(g, p, c, x, "GGGG")
}

/// the creature to tap for the reduction (if any), the X' the mana then pays and the X in all: the choice with the
/// largest X. A creature that taps for the reduction cannot tap for mana, so each is tried with its mana gone
fn harmonize_tap(g: &mut Game, p: PlayerId, c: CardId) -> Option<(Option<PermId>, i32, i32)> {
    let mut best = harmonize_x(g, p, c).map(|x| (None, x, x));
    let untapped: Vec<PermId> =
        g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).tapped).collect();
    for m in untapped {
        g.perm_mut(m).tapped = true;
        let paid = harmonize_x(g, p, c);
        g.perm_mut(m).tapped = false;
        let r = epow(g, m);
        if let Some(x) = paid
            && best.is_none_or(|(_, _, all)| x + r > all)
        {
            best = Some((Some(m), x, x + r));
        }
    }
    best
}

/// harmonize {X}{G}{G}{G}{G} (tapping a creature reduces it by its power): cast from the graveyard, then exile it
fn harmonize(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false) {
        return Ok(vec![]);
    }
    let Some((_, _, x)) = harmonize_tap(g, p, c) else { return Ok(vec![]) };
    if x < 3 {
        return Ok(vec![]);
    }
    Ok(vec![plan(1.0 + x as f64 / 2.0, "harmonize Nature's Rhythm".into(), harmonize_go, c.0 as i64)])
}

fn harmonize_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).gy.contains(&c) {
        return Ok(false);
    }
    let Some((tapper, paid_x, xx)) = harmonize_tap(g, p, c) else { return Ok(false) };
    if let Some(m) = tapper {
        g.perm_mut(m).tapped = true;
    }
    let (gn, pips) = harmonize_cost(g, p, c, paid_x).parts();
    if !pay_price(g, p, c, gn, &pips, false)? {
        if let Some(m) = tapper {
            g.perm_mut(m).tapped = false;
        }
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).gy, c);
    crate::glog!(g, "  {} harmonizes Nature's Rhythm (X={})", pname(g, p), xx);
    // (harmonize exiles the card as it leaves the stack, countered or not: the zone "gy")
    let Some((who, _)) = cast_window(g, p, c, "gy", Ctx { x: xx, ..Ctx::default() }, 5.0, vec![])? else {
        return Ok(true);
    };
    g.player_mut(p).exile.push(c);
    super::t3::put_creature(g, who, |g, y| g.db.get(y).cmc as i32 <= xx, true)?;
    Ok(true)
}

fn fifty(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    50
}

/// Tier 6: the free cast of a found line piece (Thassa's Oracle above all) needs the line's other half held, else
/// the piece stays in hand for later (a lone Oracle on the stack with a full library just wastes it).
pub fn beseech_free_ok(g: &Game, p: PlayerId, x: CardId) -> bool {
    if !super::t6_plans::is_t6(g, p) || crate::human::is_human(g, p) {
        return true;
    }
    let name = g.db.get(x).name.to_string();
    if !super::t6_pieces::is_line_piece(g, p, &name) {
        return true;
    }
    let held = super::t6_pieces::held_names(g, p);
    super::t6_pieces::completes_line(g, p, &name, &held)
}

/// what p may sacrifice to bargain: an artifact, an enchantment or a token permanent (the Treasure, Clue, Food and
/// Blood counters are tokens too)
fn bargain_fodder(g: &Game, p: PlayerId) -> (Vec<PermId>, Vec<&'static str>) {
    let pl = g.player(p);
    // a person may give up a land too (an artifact land, Urza's Saga); the AI keeps its lands
    let lands = pl.lands.iter().filter(|_| crate::human::is_human(g, p));
    let perms = pl
        .perms
        .iter()
        .chain(lands)
        .copied()
        .filter(|&m| {
            !g.perm(m).phased
                && (g.perm(m).token || card_is(g, m, Types::ARTIFACT) || card_is(g, m, Types::ENCHANTMENT))
        })
        .collect();
    let pl = g.player(p);
    let counts = [("Treasure", pl.treasures), ("Clue", pl.clues), ("Food", pl.foods), ("Blood", pl.bloods)];
    (perms, counts.iter().filter(|x| x.1 > 0).map(|x| x.0).collect())
}

/// bargain is chosen and paid as Beseech is cast (countered or not). A person picks what to sacrifice, or nothing.
/// The AI bargains a token or a spare artifact or enchantment when the card it will search for can be cast free.
fn beseech_bargain(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let key = intern(&format!("bargained_{}", c.0));
    g.player_mut(p).flag_turn.shift_remove(key);
    let (perms, tokens) = bargain_fodder(g, p);
    let (perm, token) = if crate::human::is_human(g, p) {
        let mut labels: Vec<String> =
            perms.iter().map(|&m| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(m))).collect();
        labels.extend(tokens.iter().map(|k| format!("a {k} token")));
        if labels.is_empty() {
            return Ok(());
        }
        let prompt = "Beseech the Mirror: bargain? Sacrifice an artifact, enchantment or token";
        let pick = crate::human::choices::choose(g, p, "choose", prompt, &labels, Some("no bargain"), None)?;
        let Some(k) = pick else { return Ok(()) };
        (perms.get(k).copied(), perms.get(k).is_none().then(|| tokens[k - perms.len()]))
    } else {
        let wanted = crate::ai::tutor_pick(g, p, "any")
            .is_some_and(|x| g.db.get(x).cmc <= 4 && !g.db.get(x).land && beseech_free_ok(g, p, x));
        let spare: Vec<PermId> = perms.into_iter().filter(|&m| g.perm(m).token || pval(g, m) < 2.0).collect();
        let Some(m) = min_by(&spare, |m| pval(g, m)).filter(|_| wanted) else { return Ok(()) };
        (Some(m), None)
    };
    match (perm, token) {
        (Some(m), _) => {
            crate::glog!(g, "    bargained: {} sacrifices {}", g.player(p).name, g.perm(m).name);
            if g.player(p).lands.contains(&m) {
                crate::impls::lands::sac_land(g, p, m)?;
            } else {
                die(g, m, "sac")?;
            }
        }
        (None, Some(kind)) => {
            crate::glog!(g, "    bargained: {} sacrifices a {kind} token", g.player(p).name);
            let pl = g.player_mut(p);
            match kind {
                "Treasure" => pl.sac_treasure(),
                "Food" => pl.foods -= 1,
                "Clue" => pl.clues -= 1,
                _ => pl.bloods -= 1,
            }
            if !g.hooks.is_empty() {
                let what = Call::Sacrifice { p, what: Sacrificed::Token(kind) };
                fire_trigger(g, Event::Sacrifice, what)?;
            }
        }
        (None, None) => return Ok(()),
    }
    let st = g.turn_stamp();
    g.player_mut(p).flag_turn.insert(key, st);
    Ok(())
}

/// search for a card; if bargained, a found card with mana value 4 or less may be cast free; else it goes to hand
fn beseech(g: &mut Game, p: PlayerId, c: CardId, _ctx: &Ctx) -> Res<Sym> {
    // (not taken: a copy of a bargained spell is bargained too; the next cast clears it)
    let bargained = g.player(p).flag_turn.get(intern(&format!("bargained_{}", c.0))) == Some(&g.turn_stamp());
    if crate::human::is_human(g, p) {
        let found = crate::human::choices::search(g, p, &|_, _| true, 1, "Search your library for a card", false)?;
        let Some(&x) = found.first() else { return Ok("gy") };
        g.player_mut(p).stat("tutored", 1);
        let d = g.db.get(x);
        // (cast while Beseech resolves: not past an opponent's Teferi, Time Raveler)
        let now = crate::impls::line_check::instant_speed_ok(g, p);
        if bargained && d.cmc <= 4 && !d.land && now && castable(g, p, x, "ex") {
            let prompt = format!("Beseech the Mirror: cast {} without paying its mana cost?", d.name);
            if crate::human::choices::yes_no(g, p, &prompt)? {
                g.player_mut(p).exile.push(x);
                let casts = g.player(p).spells_this_turn;
                if let Some(why) = crate::human::human::cast(g, p, x, "ex")? {
                    crate::glog!(g, "    {why}");
                }
                if g.player(p).spells_this_turn > casts {
                    return Ok("gy");
                }
                // cancelled, or it could not be cast: it goes into your hand
                if !g.player_mut(p).exile.take(x) {
                    return Ok("gy");
                }
            }
        }
        g.player_mut(p).hand.push(x);
        return Ok("gy");
    }
    let before = g.player(p).hand.clone();
    tutor(g, p, "any", "Beseech the Mirror")?;
    let new: Vec<CardId> = g.player(p).hand.iter().copied().filter(|x| !before.contains(x)).collect();
    if let Some(&x) = new.first()
        && bargained
        && g.db.get(x).cmc <= 4
        && !g.db.get(x).land
        && castable(g, p, x, "exile")
        && beseech_free_ok(g, p, x)
        && !crate::engine::cast::ai_wastes_free_cast(g, p, x)
    {
        // not cast, the found card is in hand (the bargain is an additional cost, paid as Beseech was cast)
        let _ = crate::engine::cast::cast_held(g, p, x, "lib", "exile", Ctx::default(), |h| {
            // (the cost increases, inside the cast: the record of mana spent on this spell starts with it)
            if !crate::engine::cast::pay_free_resolving(h, p, x, "exile")?.ok() {
                return Ok(false);
            }
            let taken = remove_card(&mut h.player_mut(p).hand, x);
            if taken {
                crate::glog!(h, "    bargained: {} is cast free", h.db.get(x).name);
            }
            Ok(taken)
        })?;
    }
    Ok("gy")
}

/// t5.IC_COMBO_ART: the artifacts of the Isochron / Power Artifact combos (Whir of Invention finds them first)
const IC_COMBO_ART: [&str; 6] = [
    "Isochron Scepter",
    "Power Artifact",
    "Basalt Monolith",
    "Grim Monolith",
    "Mycosynth Lattice",
    "Rings of Brighthearth",
];

fn whir_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if total_mana_spell(g, p, _c, false) >= 5 { 55 } else { 0 }
}

/// --- t6-ai: the untapped artifacts Whir of Invention's improvise taps: every untapped artifact that is not a mana rock
/// (a rock is tapped for mana instead) and every artifact token. Each pays for {1} of X.
pub fn improvise_arts(g: &Game, p: PlayerId) -> Vec<PermId> {
    artifact_perms(g, p)
        .filter(|&m| !g.perm(m).tapped && !g.perm(m).cd.is_some_and(|c| g.db.get(c).tag(Tag::Rock)))
        .collect()
}

/// the artifact tokens that can improvise and that no payment uses (a Treasure may be spent for mana instead)
pub fn improvise_tokens(g: &Game, p: PlayerId) -> u32 {
    artifact_tokens(g, p).saturating_sub(g.player(p).treasures)
}

/// X = spare mana (improvise: untapped artifacts help pay); the best artifact with mana value X or less. The line
/// planner's card (`Player::plan_tutor`) when it meets the restriction (--- t6-ai).
fn whir(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let mut x = ctx.x;
    let arts = improvise_arts(g, p);
    for &m in &arts {
        g.perm_mut(m).tapped = true;
    }
    // the tokens too; a Treasure the mana payment did not sacrifice is untapped
    x += arts.len() as i32 + artifact_tokens(g, p) as i32;
    let art = |g: &Game, y: CardId| g.db.get(y).types.has(Types::ARTIFACT) && g.db.get(y).cmc as i32 <= x;
    let prompt = format!("Whir of Invention: search your library for an artifact card with mana value {x} or less");
    let got = crate::engine::zones::search_cards(g, p, 1, &prompt, &art, &mut |g, cs| {
        let planned = g.player(p).plan_tutor.filter(|t| g.settings.xtutor && cs.contains(t));
        let best = || {
            first_max(cs, |y| (IC_COMBO_ART.contains(&&*g.db.get(y).name), card_worth(g, p, y, false), g.db.get(y).cmc))
        };
        planned.or_else(best).into_iter().collect()
    })?;
    for y in got {
        enter(g, p, y, Enter::default())?;
    }
    Ok("gy")
}

fn transmute_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let cheap = g.player(p).perms.iter().any(|&m| card_is(g, m, Types::ARTIFACT) && pval(g, m) < 3.0);
    if cheap { 50 } else { 0 }
}

/// sacrifice an artifact, search an artifact: onto the battlefield if you pay the difference in mana value
/// --- c1-t6-lines: the artifact Transmute Artifact sacrifices. For a planned target (`Player::plan_tutor`): of the cheap
/// ones (worth under 3: a Mox, Sol Ring, a Talisman) the one with the highest mana value, so the difference to pay is
/// smallest. Otherwise the least valuable.
pub fn transmute_fodder(g: &Game, p: PlayerId) -> Option<PermId> {
    let arts: Vec<PermId> =
        g.player(p).perms.iter().copied().filter(|&m| card_is(g, m, Types::ARTIFACT) && !g.perm(m).phased).collect();
    let cmc = |m: PermId| crate::engine::values::mv_of(g, m);
    if g.player(p).plan_tutor.is_some() {
        let cheap: Vec<PermId> = arts.iter().copied().filter(|&m| pval(g, m) < 3.0).collect();
        if let Some(m) = cheap.iter().copied().max_by_key(|&m| cmc(m)) {
            return Some(m);
        }
    }
    min_by(&arts, |m| pval(g, m))
}

fn transmute(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let person = crate::human::is_human(g, p);
    let s = if person {
        let arts: Vec<PermId> = g
            .player(p)
            .perms
            .iter()
            .copied()
            .filter(|&m| card_is(g, m, Types::ARTIFACT) && !g.perm(m).phased)
            .collect();
        crate::human::cards::pick_perm(g, p, "pick", "Transmute Artifact: sacrifice an artifact", &arts, None)?
    } else {
        transmute_fodder(g, p)
    };
    let Some(s) = s else { return Ok("gy") };
    let mv = crate::engine::values::mv_of(g, s);
    die(g, s, "sac")?;
    if person {
        let pred = |g: &Game, y: CardId| g.db.get(y).types.has(Types::ARTIFACT);
        let prompt = "Transmute Artifact: search your library for an artifact card";
        let Some(&found) = crate::human::choices::search(g, p, &pred, 1, prompt, true)?.first() else {
            return Ok("gy");
        };
        let diff = g.db.get(found).cmc.saturating_sub(mv);
        let ask = format!("Transmute Artifact: pay {{{diff}}} to put {} onto the battlefield?", g.db.get(found).name);
        if diff == 0 || crate::human::mana::pay_tax_ask(g, p, diff, "Transmute Artifact", Some(ask))?.ok() {
            enter(g, p, found, Enter::default())?;
        } else {
            crate::engine::zones::put_in_gy(g, p, found);
        }
        return Ok("gy");
    }
    let art = |g: &Game, y: CardId| g.db.get(y).types.has(Types::ARTIFACT);
    let prompt = "Transmute Artifact: search your library for an artifact card";
    let got = crate::engine::zones::search_cards(g, p, 1, prompt, &art, &mut |g, cs| {
        if cs.is_empty() {
            return vec![];
        }
        let wish = crate::ai::plans::wish_list(g, p);
        // --- c1-t6-lines: the line planner named the artifact it is after
        let planned = g.player(p).plan_tutor.filter(|t| cs.contains(t));
        let best = planned.unwrap_or_else(|| {
            first_max(cs, |y| {
                let d = g.db.get(y);
                (wish.contains(&y) && can_pay(g, p, d.cmc.saturating_sub(mv), "", false), card_worth(g, p, y, false))
            })
            .unwrap()
        });
        vec![best]
    })?;
    let Some(&best) = got.first() else { return Ok("gy") };
    let diff = g.db.get(best).cmc.saturating_sub(mv);
    let what = format!("Transmute Artifact: put {} onto the battlefield", g.db.get(best).name);
    let paid = match diff {
        0 => true,
        _ => may_pay(g, p, &[(diff, "")], &what)?.is_some(),
    };
    if paid {
        enter(g, p, best, Enter::default())?;
    } else {
        g.player_mut(p).gy.push(best);
    }
    Ok("gy")
}

/// cycling {2} when there is nothing worth returning
fn unearth_cycle(g: &mut Game, c: CardId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    let target = g.player(p).gy.iter().any(|&x| g.db.get(x).creature && g.db.get(x).cmc <= 3);
    if target || !can_pay(g, p, 2, "", false) {
        return Ok(vec![]);
    }
    Ok(vec![Opt::uses(0.8, "cycle Unearth".into(), crate::hooks::CardUse::Ability, unearth_go, c.0 as i64)])
}

fn unearth_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !can_pay(g, p, 2, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 2, "", false)?.ok() {
        return Ok(false);
    }
    crate::engine::zones::discard_cards(g, p, &[c])?;
    crate::engine::stack::ability_run(g, p, None, Some(c), "cycling: draw a card", None, None, |g| {
        draw(g, p, 1, false)
    })?;
    Ok(true)
}

// ================================================================== Wishclaw Talisman: the opponent uses it back
fn wishes(g: &Game, src: PermId) -> i64 {
    g.perm(src).data.get(DataKey::Wishes).map_or(3, Val::int)
}

/// Tier 6: Wishclaw Talisman hands the opponents a tutor once it is used, so the AI activates it only on a turn the
/// tutored card finishes a line and can be cast at once with the mana left after the {1} (or one of the library's
/// line-completing cards costs nothing to cast: a free spell or a 0-cost piece).
pub fn wishclaw_ok(g: &Game, p: PlayerId) -> bool {
    if !super::t6_plans::is_t6(g, p) || crate::human::is_human(g, p) {
        return true;
    }
    let left = (total_mana(g, p, false) as i32 - 1).max(0);
    super::t6_pieces::completers_in_library(g, p).into_iter().any(|x| g.db.get(x).cmc as i32 <= left)
}

/// three wishes: {1},{T} tutor (on your turn), then the most threatening opponent gains control and uses it on theirs
fn wishclaw(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner
        || g.perm(src).tapped
        || !crate::engine::mana::can_pay_tapping(
            g,
            p,
            &[src],
            crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0),
            "",
        )
        || wishes(g, src) <= 0
    {
        return Ok(vec![]);
    }
    if g.active != Some(p) && post.is_some() {
        return Ok(vec![]);
    }
    if !wishclaw_ok(g, p) {
        return Ok(vec![]);
    }
    let u = if crate::ai::plans::wish_list(g, p).is_empty() { 1.5 } else { 3.5 };
    Ok(vec![ability(u, "Wishclaw Talisman".into(), src, wishclaw_go, 0)])
}

/// the search: a Tier 6 AI takes the cheapest line-completing card it can cast at once; everyone else tutors as usual
fn wishclaw_search(g: &mut Game, p: PlayerId) -> Res {
    if super::t6_plans::is_t6(g, p) && !crate::human::is_human(g, p) {
        let left = (total_mana(g, p, false) as i32).max(0);
        let all = searchable(g, p);
        if crate::engine::zones::agent_search(g, p, &all, 1, "search for a card", true)? {
            return Ok(());
        }
        let seen = searchable(g, p);
        let pick = super::t6_pieces::completers_in_library(g, p)
            .into_iter()
            .filter(|x| seen.contains(x))
            .filter(|&x| g.db.get(x).cmc as i32 <= left)
            .min_by_key(|&x| g.db.get(x).cmc);
        if let Some(x) = pick {
            if take_found(g, p, x) {
                g.player_mut(p).hand.push(x);
                g.player_mut(p).stat("tutored", 1);
                crate::ai::rules::mark_tutored(g, p, x); // --- phase4-rules
                crate::engine::tutors::log_found(g, p, x, "hand", "Wishclaw Talisman");
            }
            shuffle_library(g, p);
            return Ok(());
        }
    }
    tutor(g, p, "any", "Wishclaw Talisman")
}

fn wishclaw_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if g.perm(src).tapped || !can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0), "", false) {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_tapping(
        g,
        p,
        &[src],
        crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0),
        "",
    )? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    let w = wishes(g, src) - 1;
    g.perm_mut(src).data.set(DataKey::Wishes, Val::Int(w));
    crate::engine::stack::ability_run(g, p, Some(src), None, "search for a card", Some(7.0), None, |g| {
        wishclaw_search(g, p)?;
        if let Some(q) = super::t3::top_threat(g, p)
            && on(g, p, src)
            && wishes(g, src) > 0
        {
            crate::impls::kr_weaponry::control_changed(g, src);
            g.player_mut(p).perms.retain(|&x| x != src);
            g.perm_mut(src).owner = q;
            g.player_mut(q).perms.push(src);
            g.perm_mut(src).tapped = false;
            g.bf_ver += 1;
            crate::glog!(g, "    {} gains control of Wishclaw Talisman", pname(g, q));
        }
        Ok(())
    })?;
    Ok(true)
}

// ================================================================== Aura of Silence, Soul-Guide Lantern
fn silence_target(g: &Game, p: PlayerId) -> Option<PermId> {
    best_opp_nonland(g, p, |g, m| card_is(g, m, Types::ARTIFACT) || card_is(g, m, Types::ENCHANTMENT))
}

/// sacrifice: destroy a valuable artifact or enchantment
fn aura_silence(g: &mut Game, src: Src, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner {
        return Ok(vec![]);
    }
    let Some(t) = silence_target(g, p) else { return Ok(vec![]) };
    if pval(g, t) < 5.0 {
        return Ok(vec![]);
    }
    let label = format!("sacrifice Aura of Silence -> {}", g.perm(t).name);
    Ok(vec![ability(pval(g, t) - 3.0, label, src, aura_silence_go, t.0 as i64)])
}

fn aura_silence_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let t = PermId(arg as u32);
    if !on(g, p, src) || !g.perm(t).on_bf {
        return Ok(false);
    }
    die(g, src, "sac")?;
    let cd = g.perm(src).cd.unwrap();
    let name = format!("destroy {}", g.perm(t).name);
    let mut t = t;
    if crate::engine::stack::ability_window_card(
        g,
        p,
        cd,
        &name,
        None,
        crate::engine::stack::aim(&mut t, crate::engine::stack::rule::artifact_or_enchantment),
    )? && g.perm(t).on_bf
    {
        apply_removal(g, Some(p), t, "destroy", None)?;
    }
    Ok(true)
}

/// exiles a card from an opponent's graveyard on entry
fn lantern_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m == src && crate::human::is_human(g, o) {
        return crate::human::karn::lantern_enters(g, src); // the person chooses the card, from any graveyard
    }
    if m != src || !g.opps(o).any(|q| !g.player(q).gy.is_empty()) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "exile a card from a graveyard", None)? {
        return Ok(());
    }
    let cands: Vec<(PlayerId, CardId)> = g.opps(o).flat_map(|q| g.player(q).gy.iter().map(move |&x| (q, x))).collect();
    if let Some((q, x)) = first_max(&cands, |(_, x)| {
        let d = g.db.get(x);
        (d.creature, d.bomb, d.cmc)
    }) {
        remove_card(&mut g.player_mut(q).gy, x);
        g.player_mut(q).exile.push(x);
    }
    Ok(())
}

/// sacrificed for a card when no opposing graveyard holds a creature worth exiling
fn lantern_draw(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner
        || post.is_none()
        || !can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0), "", false)
    {
        return Ok(vec![]);
    }
    if g.opps(p).flat_map(|q| g.player(q).gy.iter()).any(|&x| g.db.get(x).creature && g.db.get(x).bomb >= 5) {
        return Ok(vec![]);
    }
    if total_mana(g, p, false) < 4 {
        return Ok(vec![]);
    }
    Ok(vec![ability(0.7, "Soul-Guide Lantern draw".into(), src, lantern_go, 0)])
}

pub(crate) fn lantern_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !on(g, p, src) || !can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0), "", false) {
        return Ok(false);
    }
    if !pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0), "", false)?.ok() {
        return Ok(false);
    }
    die(g, src, "sac")?;
    let cd = g.perm(src).cd.unwrap();
    if ability_window_card(g, p, cd, "draw a card")? {
        draw(g, p, 1, false)?;
    }
    Ok(true)
}

// ================================================================== blocking rules
/// Silent Arbiter: no more than one creature can block each combat
fn arbiter_block(
    g: &mut Game,
    _src: Src,
    _p: PlayerId,
    _atk: &[PermId],
    _d: PlayerId,
    assign: &mut Vec<(PermId, PermId)>,
) -> Res {
    if assign.len() > 1 {
        let keep = first_max(assign, |(a, _)| pval(g, a)).unwrap();
        assign.clear();
        assign.push(keep);
    }
    Ok(())
}

/// Archangel of Tithes: while it attacks, creatures can't block unless their controller pays {1} each
fn tithes_block(
    g: &mut Game,
    src: Src,
    p: PlayerId,
    atk: &[PermId],
    d: PlayerId,
    assign: &mut Vec<(PermId, PermId)>,
) -> Res {
    if p != g.perm(src).owner || !atk.contains(&src) {
        return Ok(());
    }
    let mut kept = vec![];
    for (a, b) in assign.drain(..).collect::<Vec<_>>() {
        let paid = if crate::human::is_human(g, d) {
            let prompt = format!("Archangel of Tithes: pay {{1}} to block {} with {}?", g.perm(a).name, g.perm(b).name);
            crate::human::mana::pay_tax_ask(g, d, 1, "Archangel of Tithes", Some(prompt))?.ok()
        } else {
            can_pay(g, d, 1, "", false) && pay(g, d, 1, "", false)?.ok()
        };
        if paid {
            kept.push((a, b));
        }
    }
    *assign = kept;
    Ok(())
}

/// Norn's Annex: its {W/P} per attacker is annex_life's (attack_tax 0)
fn annex_tax(_g: &Game, _src: Src, _attacker: PlayerId, _d: PlayerId) -> Option<i32> {
    Some(0)
}

// ================================================================== graveyard triggers: Syr Konrad
/// a creature card milled or discarded deals 1 to each opponent
fn konrad_mill(g: &mut Game, src: Src, _p: PlayerId, cards: &[CardId]) -> Res {
    let n = cards.iter().filter(|&&c| g.db.get(c).creature).count() as i32;
    let o = g.perm(src).owner;
    if n > 0 && trigger_window(g, o, Some(src), &format!("{n} damage to each opponent"), None)? {
        for q in g.opps(o).collect::<Vec<_>>() {
            lose_life(g, q, n, Some(o), "triggers", None)?;
        }
    }
    Ok(())
}

// ================================================================== Glimpse of Nature
fn glimpse_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let cheap = g.player(p).hand.iter().filter(|&&x| g.db.get(x).creature && g.db.get(x).cmc <= 2).count();
    if cheap >= 2 { 55 } else { 0 }
}

/// this turn, each creature spell you cast draws a card
fn glimpse(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let st = g.turn_stamp();
    let pl = g.player_mut(p);
    pl.glimpse = true;
    pl.glimpse_turn = Some(st);
    Ok("gy")
}

// ================================================================== Chatterfang
/// p's Squirrels but Chatterfang itself, tokens first (the AI sacrifices from the front)
pub fn squirrels(g: &Game, p: PlayerId) -> Vec<PermId> {
    let mut all: Vec<PermId> = g.player(p).perms.clone();
    all.retain(|&m| {
        let x = g.perm(m);
        !x.phased
            && !x.name.starts_with("Chatterfang")
            && g.is_creature(m)
            && crate::engine::chars::has_subtype(g, m, "squirrel")
    });
    all.sort_by_key(|&m| !g.perm(m).token);
    all
}

/// {B}, sacrifice X Squirrels: target creature gets +X/-X
fn fang(g: &mut Game, src: Src, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner || !can_pay(g, p, 0, "B", false) {
        return Ok(vec![]);
    }
    let n = squirrels(g, p).len() as i32;
    let Some(t) = best_opp_creature(g, p, |g, m| etgh(g, m) <= n) else { return Ok(vec![]) };
    if pval(g, t) < 4.0 {
        return Ok(vec![]);
    }
    let x = etgh(g, t);
    let label = format!("Chatterfang -> {}", g.perm(t).name);
    Ok(vec![ability(pval(g, t) - 0.5 * x as f64, label, src, fang_go, pack(t.0, x.max(0) as u32))])
}

pub(crate) fn fang_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let (t, x) = unpack(arg);
    let (t, x) = (PermId(t), x as i32);
    if !g.perm(t).on_bf || !can_pay(g, p, 0, "B", false) {
        return Ok(false);
    }
    if !pay(g, p, 0, "B", false)?.ok() {
        return Ok(false);
    }
    for m in squirrels(g, p).into_iter().take(x.max(0) as usize) {
        die(g, m, "sac")?;
    }
    let name = format!("+{x}/-{x} to {}", g.perm(t).name);
    let mut t = t;
    if !ability_window(
        g,
        p,
        Some(src),
        &name,
        None,
        crate::engine::stack::aim(&mut t, crate::engine::stack::rule::creature),
    )? || !g.perm(t).on_bf
    {
        return Ok(true);
    }
    if !untargetable(g, t) && crate::engine::ward::pay_ward(g, p, t)? {
        super::t3::eot(g, t, x, -x);
        if etgh(g, t) <= 0 {
            die(g, t, "sba")?;
        }
    }
    Ok(true)
}

// ================================================================== Grist: repeat on Insects
/// rules2._grist_plus: Grist's +1 (it replaces t3's): an Insect and mill one, again while the milled card is an Insect
/// (a loyalty counter each time)
pub fn grist_plus(g: &mut Game, p: PlayerId, src: PermId) -> Res {
    loop {
        let spec = Tokens { color: Some(Colors::from_letters("BG")), types: vec!["insect"], ..Tokens::new(1, 1) };
        make_tokens(g, p, spec)?;
        let Some(c) = g.player_mut(p).library.pop() else { return Ok(()) };
        g.player_mut(p).gy.push(c);
        if !g.db.get(c).has_subtype("insect") {
            return Ok(());
        }
        let x = g.perm_mut(src);
        x.loyalty = Some(x.loyalty.unwrap_or(0) + 1);
    }
}

// ================================================================== Detention Sphere, Eldrazi Displacer, Charming Prince
/// a permanent's name as "with the same name" compares it (CR 201.2): a card's (or the card it copies), a named
/// token's, or what an unnamed token was made as: its types (CR 111.4), else its colours and size
#[derive(PartialEq, Eq)]
enum Named {
    Name(Sym),
    Types(Vec<Sym>, bool),
    Plain(Colors, i32, i32, bool),
}

/// None for a face-down permanent, which has no name (CR 708.2)
fn named(g: &Game, m: PermId) -> Option<Named> {
    let x = g.perm(m);
    if x.data.truthy(DataKey::Facedown) {
        return None;
    }
    if x.cd.is_some() || x.name != "Token" {
        return Some(Named::Name(x.name));
    }
    let types = if x.born_types.is_empty() { &x.ttypes } else { &x.born_types };
    let mut kinds: Vec<Sym> =
        types.iter().copied().filter(|t| !matches!(*t, "artifact" | "creature" | "enchantment" | "land")).collect();
    kinds.sort_unstable();
    Some(if kinds.is_empty() && !x.army {
        Named::Plain(x.colors, x.pow, x.tgh, x.fly)
    } else {
        Named::Types(kinds, x.army)
    })
}

/// what goes when t is targeted: it and all other permanents with the same name, whoever controls them
fn dsphere_same(g: &Game, src: PermId, t: PermId) -> Vec<PermId> {
    let name = named(g, t);
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&x| x != src && !g.perm(x).phased && (x == t || (name.is_some() && named(g, x) == name)))
        .collect()
}

/// "target nonland permanent not named Detention Sphere": the targets o may take, their own included
fn dsphere_cands(g: &Game, o: PlayerId, src: PermId) -> Vec<PermId> {
    let sphere = Named::Name(g.perm(src).name);
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&x| {
            x != src
                && !super::common::is_land_object(g, x)
                && named(g, x).as_ref() != Some(&sphere)
                && super::common::may_be_targeted(g, o, src, x)
        })
        .collect()
}

/// the AI's target: the opposing permanent that takes the most from the opponents, less what goes with it of its
/// own, whose ward it can pay; none that takes no more from them than from itself
fn dsphere_target(g: &Game, o: PlayerId, src: PermId) -> Option<PermId> {
    // (each permanent counts for something, so that a mana rock of worth 0 still counts)
    let worth = |t: PermId| -> f64 {
        dsphere_same(g, src, t)
            .iter()
            .map(|&x| if g.perm(x).owner == o { -(pval(g, x) + 0.1) } else { pval(g, x) + 0.1 })
            .sum()
    };
    let mut cs: Vec<(PermId, f64)> = dsphere_cands(g, o, src)
        .into_iter()
        .filter(|&x| g.perm(x).owner != o)
        .map(|x| (x, worth(x)))
        .filter(|&(_, v)| v > 0.0)
        .collect();
    cs.sort_by(|a, b| b.1.total_cmp(&a.1));
    let ranked: Vec<(PermId, usize)> = cs.into_iter().map(|(x, _)| (x, 0)).collect();
    crate::engine::ward::ward_picks(g, o, &ranked, &[1]).first().copied()
}

/// exiles a nonland permanent and every other one with its name (tokens are gone for good); they return when it leaves
fn dsphere(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    let person = crate::human::is_human(g, o);
    if if person { dsphere_cands(g, o, src).is_empty() } else { dsphere_target(g, o, src).is_none() } {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "exile a nonland permanent and all with its name", Some(5.0))? {
        return Ok(());
    }
    let t = if person {
        let prompt = "Detention Sphere: exile which nonland permanent (and all with its name)?";
        super::common::person_targets(g, o, prompt, &dsphere_cands(g, o, src), 1, true)?.first().copied()
    } else {
        dsphere_target(g, o, src)
    };
    let Some(t) = t else { return Ok(()) };
    // the one target's ward, then "all other permanents with the same name"
    crate::engine::damage::targeted(g, o, &[t], |g| dsphere_exile(g, src, t))
}

fn dsphere_exile(g: &mut Game, src: PermId, t: PermId) -> Res {
    let x = g.perm(t);
    let name = if x.cd.is_some() { x.name.to_string() } else { crate::human::legal::token_name(g, x) };
    let same = dsphere_same(g, src, t);
    g.perm_mut(src).data.set(DataKey::Held, Val::List(vec![]));
    for x in same {
        if g.perm(x).token {
            leave(g, x)?;
            crate::engine::zones::exiled_from_bf(g, x, None)?;
        } else {
            let (cd, q) = (g.perm(x).cd.unwrap(), g.perm(x).owner);
            let n0 = g.player(q).exile.len();
            exile_perm(g, x)?;
            // linked when it reached exile (a commander may go to the command zone instead)
            let e = if g.player(q).exile.len() > n0 {
                super::common::link_exiled(g, q, cd, src)
            } else {
                Val::List(vec![Val::Card(cd), Val::Player(q)])
            };
            if let Some(Val::List(h)) = g.perm_mut(src).data.get_mut(DataKey::Held) {
                h.push(e);
            }
        }
    }
    crate::glog!(g, "    Detention Sphere exiles every {name}");
    Ok(())
}

fn dsphere_back(g: &mut Game, _src: Src, m: PermId) -> Res {
    let held = match g.perm(m).data.get(DataKey::Held) {
        Some(Val::List(h)) => h.clone(),
        _ => vec![],
    };
    for v in held {
        if let Some((cd, q, i)) = super::common::linked(g, &v)
            && g.player(q).alive
        {
            g.player_mut(q).exile.remove(i);
            enter(g, q, cd, Enter::default())?;
        }
    }
    Ok(())
}

/// {2}{C}: blink an opponent's token (it's gone)
fn displacer(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner || post.is_none() || !can_pay(g, p, 3, "", false) {
        return Ok(vec![]);
    }
    let toks: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| g.perm(m).token && g.is_creature(m) && !untargetable(g, m))
        .collect();
    let Some(t) = max_by(&toks, |m| epow(g, m) as f64) else { return Ok(vec![]) };
    if epow(g, t) < 3 {
        return Ok(vec![]);
    }
    let u = 1.0 + 0.4 * epow(g, t) as f64;
    Ok(vec![ability(u, "Eldrazi Displacer on a token".into(), src, displacer_go, t.0 as i64)])
}

fn displacer_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let t = PermId(arg as u32);
    if !g.perm(t).on_bf || !can_pay(g, p, 3, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 3, "", false)?.ok() {
        return Ok(false);
    }
    let name = format!("blink {}", g.perm(t).name);
    let mut t = t;
    if ability_window(
        g,
        p,
        Some(src),
        &name,
        None,
        crate::engine::stack::aim(&mut t, crate::engine::stack::rule::other(src)),
    )? && g.perm(t).on_bf
    {
        if g.perm(t).token {
            leave(g, t)?;
            crate::engine::zones::exiled_from_bf(g, t, None)?;
            crate::glog!(g, "  {} blinks {} with Eldrazi Displacer (a token: gone)", pname(g, p), g.perm(t).name);
        } else if let Some(n) = crate::impls::t2::blink(g, p, t)? {
            g.perm_mut(n).tapped = true; // "return it to the battlefield tapped under its owner's control"
            crate::glog!(g, "  {} blinks {} with Eldrazi Displacer", pname(g, p), g.perm(n).name);
        }
    }
    Ok(true)
}

/// Charming Prince: choose one: scry 2; you gain 3 life; exile another target creature you own, then return it to the
/// battlefield under your control at the beginning of the next end step (`g.eot_returns`, so it does not depend on the
/// Prince staying). A person picks the mode; the AI blinks its best creature with an enters trigger, else gains 3 life.
fn prince(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    if !trigger_window(g, o, Some(src), "scry 2, gain 3 life, or blink a creature", None)? {
        return Ok(());
    }
    let cands = prince_targets(g, o, src);
    if crate::human::is_human(g, o) {
        return prince_person(g, o, &cands);
    }
    let cs: Vec<PermId> =
        cands.into_iter().filter(|&x| !g.perm(x).token && g.perm(x).cd.is_some() && etb_val(g, x) > 0.0).collect();
    if let Some(t) = max_by(&cs, |x| etb_val(g, x)) {
        prince_blink(g, o, t)?;
    } else {
        gain(g, o, 3)?;
    }
    Ok(())
}

/// the creatures o owns that Charming Prince `src` may target: on the battlefield under anyone's control (an
/// opponent's control of it does not matter), hexproof, shroud and protection from white respected
fn prince_targets(g: &Game, o: PlayerId, src: PermId) -> Vec<PermId> {
    let white = colors_of(g, src);
    g.players
        .iter()
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&x| {
            x != src
                && g.perm(x).orig == o
                && g.is_creature(x)
                && super::vondam_elspeth::may_target(g, o, x)
                && !protected_from(g, x, white)
        })
        .collect()
}

fn prince_person(g: &mut Game, o: PlayerId, cands: &[PermId]) -> Res {
    let mut labels = vec!["scry 2".to_string(), "you gain 3 life".to_string()];
    if !cands.is_empty() {
        labels
            .push("exile another target creature you own, then return it at the beginning of the next end step".into());
    }
    let k = crate::human::choices::choose(g, o, "choose", "Charming Prince: choose one", &labels, None, None)?;
    match k.unwrap_or(1) {
        0 => crate::ai::topdeck::scry(g, o, 2, false)?,
        2 => {
            let prompt = "Charming Prince: exile which creature you own?";
            if let Some(t) = crate::human::cards::pick_perm(g, o, "target", prompt, cands, None)? {
                prince_blink(g, o, t)?;
            }
        }
        _ => gain(g, o, 3)?,
    }
    Ok(())
}

/// exile t (a token is gone for good); its card returns under o's control at the beginning of the next end step
fn prince_blink(g: &mut Game, o: PlayerId, t: PermId) -> Res {
    // an opponent controls it: its ward triggers (pay it or the ability is countered)
    if g.perm(t).owner != o && !crate::engine::ward::pay_ward(g, o, t)? {
        return Ok(());
    }
    let x = g.perm(t);
    let (card, token, name) = (x.phys.or(x.cd), x.token, x.name);
    exile_perm(g, t)?;
    if let Some(c) = card
        && !token
        && g.player(o).exile.contains(&c)
    {
        g.eot_returns.push((o, c));
        crate::glog!(g, "    Charming Prince exiles {name} until the beginning of the next end step");
    } else {
        crate::glog!(g, "    Charming Prince exiles {name}");
    }
    Ok(())
}

// ================================================================== pumps: Battle Cry Goblin, Purphoros, Scourge, Resplendent, Rionya
/// {1}{R}: Goblins +1/+0 before a wide attack
fn bcg_pump(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner || post != Some(false) || !can_pay(g, p, 1, "R", false) {
        return Ok(vec![]);
    }
    let gobs = ready_attackers(g, p).into_iter().filter(|&m| has_type(g, m, "goblin")).count();
    if gobs < 4 || g.player(p).bcg_turn == Some(g.turn_stamp()) {
        return Ok(vec![]);
    }
    Ok(vec![ability(0.3 * gobs as f64, "Battle Cry Goblin pump".into(), src, bcg_go, 0)])
}

fn bcg_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !can_pay(g, p, 1, "R", false) {
        return Ok(false);
    }
    if !pay(g, p, 1, "R", false)?.ok() {
        return Ok(false);
    }
    g.player_mut(p).bcg_turn = Some(g.turn_stamp());
    if !ability_window(g, p, Some(src), "Goblins get +1/+0", None, None)? {
        return Ok(true);
    }
    for m in g.player(p).perms.clone() {
        if g.is_creature(m) && has_type(g, m, "goblin") {
            super::t3::eot(g, m, 1, 0);
        }
    }
    Ok(true)
}

/// rules2.purph_update: Purphoros is a creature only with devotion to red 5 or more
fn purph_update(g: &mut Game, src: PermId) {
    let on_ = devotion(g, g.perm(src).owner, 'R') >= 5;
    g.perm_mut(src).data.set(DataKey::Anim, Val::Bool(on_));
}

/// 2 damage to each opponent per creature entering (the devotion check is bookkeeping, before the window)
fn purph_on(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        let x = g.perm_mut(src);
        (x.pow, x.tgh) = (6, 5);
    }
    purph_update(g, src);
    let o = g.perm(src).owner;
    if g.perm(m).owner == o
        && g.is_creature(m)
        && m != src
        && trigger_window(g, o, Some(src), "2 damage to each opponent", None)?
    {
        for q in g.opps(o).collect::<Vec<_>>() {
            lose_life(g, q, 2, Some(o), "triggers", Some(true))?;
        }
    }
    Ok(())
}

/// {2}{R}: creatures +1/+0 before a wide attack
fn purph_pump(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    purph_update(g, src);
    if p != g.perm(src).owner || post != Some(false) || !can_pay(g, p, 2, "R", false) {
        return Ok(vec![]);
    }
    let ready = ready_attackers(g, p).len();
    if ready < 4 || g.player(p).purph_turn == Some(g.turn_stamp()) {
        return Ok(vec![]);
    }
    Ok(vec![ability(0.3 * ready as f64, "Purphoros pump".into(), src, purph_go, 0)])
}

fn purph_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !can_pay(g, p, 2, "R", false) {
        return Ok(false);
    }
    if !pay(g, p, 2, "R", false)?.ok() {
        return Ok(false);
    }
    g.player_mut(p).purph_turn = Some(g.turn_stamp());
    if !ability_window(g, p, Some(src), "creatures get +1/+0", None, None)? {
        return Ok(true);
    }
    for m in g.player(p).perms.clone() {
        if g.is_creature(m) {
            super::t3::eot(g, m, 1, 0);
        }
    }
    Ok(true)
}

fn purph_ind(_g: &Game, src: Src, m: PermId, kw: Sym) -> bool {
    kw == "indestructible" && m == src
}

/// {R}: +1/+0 before an open attack (firebreathing)
fn scourge_fire(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if p != x.owner || post != Some(false) || x.tapped || x.sick || total_mana(g, p, false) < 4 {
        return Ok(vec![]);
    }
    if !super::lands::open_attack(g, p, epow(g, src), true) {
        return Ok(vec![]);
    }
    let n = total_mana(g, p, false) as i32 - 2;
    if !can_pay(g, p, (n - 1).max(0) as u32, "R", false) {
        return Ok(vec![]);
    }
    Ok(vec![ability(0.4 * n as f64, "Scourge of Valkas firebreathing".into(), src, scourge_go, n as i64)])
}

fn scourge_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let n = arg as i32;
    let gn = (n - 1).max(0) as u32;
    if !can_pay(g, p, gn, "R", false) {
        return Ok(false);
    }
    if !pay(g, p, gn, "R", false)?.ok() {
        return Ok(false);
    }
    if ability_window(g, p, Some(src), &format!("+{n}/+0"), None, None)? && on(g, p, src) {
        super::t3::eot(g, src, n, 0);
    }
    Ok(true)
}

/// {3}{W}{W}{W}: +2/+2 and lifelink until end of turn (it gave +2/+0 before, short of the Oracle text)
fn resplendent_pump(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner || post != Some(false) || g.perm(src).tapped || !can_pay(g, p, 3, "WWW", false) {
        return Ok(vec![]);
    }
    Ok(vec![ability(1.2, "Resplendent Angel pump".into(), src, resplendent_go, 0)])
}

fn resplendent_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !can_pay(g, p, 3, "WWW", false) {
        return Ok(false);
    }
    if !pay(g, p, 3, "WWW", false)?.ok() {
        return Ok(false);
    }
    if ability_window(g, p, Some(src), "+2/+2 and lifelink", None, None)? && on(g, p, src) {
        super::t3::eot(g, src, 2, 2);
        eot_kw(g, src, "lifelink");
    }
    Ok(true)
}

fn rionya_cands(g: &Game, p: PlayerId, src: PermId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && m != src && g.perm(m).cd.is_some() && !g.perm(m).phased)
        .collect()
}

/// each combat: 1 + (instants and sorceries cast this turn) hasty token copies of a creature, exiled at end step
fn rionya_x(g: &mut Game, src: Src, p: PlayerId) -> Res<Vec<PermId>> {
    if p != g.perm(src).owner || rionya_cands(g, p, src).is_empty() {
        return Ok(vec![]);
    }
    if !trigger_window(g, p, Some(src), "create hasty token copies of a creature", None)? {
        return Ok(vec![]);
    }
    let cs = rionya_cands(g, p, src);
    let Some(t) = max_by(&cs, |m| epow(g, m) as f64 + etb_val(g, m)) else { return Ok(vec![]) };
    let x = 1 + casts_isc(g, p);
    let mut out = vec![];
    for _ in 0..x {
        if let Some(tok) = crate::engine::zones::enter_copy_of(g, p, t, None)? {
            g.perm_mut(tok).sick = false;
            g.perm_mut(tok).data.set(DataKey::Rionya, Val::Bool(true));
            out.push(tok);
        }
    }
    crate::glog!(g, "    Rionya makes {} hasty copies of {}", out.len(), g.perm(t).name);
    Ok(out)
}

fn rionya_exile(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let copies = |g: &Game| -> Vec<PermId> {
        g.player(p).perms.iter().copied().filter(|&m| g.perm(m).data.truthy(DataKey::Rionya)).collect()
    };
    if p == g.perm(src).owner
        && !copies(g).is_empty()
        && trigger_window(g, p, Some(src), "exile the token copies", Some(1.0))?
    {
        for m in copies(g) {
            leave(g, m)?;
            crate::engine::zones::exiled_from_bf(g, m, None)?;
        }
    }
    Ok(())
}

// ================================================================== Stoneforge Mystic, Gilded Goose, Legion's Landing, Destiny Spinner
/// {1}{W}, {T}: put an Equipment card from your hand onto the battlefield
fn sfm_put(g: &mut Game, src: Src, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if p != x.owner || x.tapped || x.sick || !crate::engine::mana::can_pay_tapping(g, p, &[src], 1, "W") {
        return Ok(vec![]);
    }
    let eq: Vec<CardId> = g.player(p).hand.iter().copied().filter(|&c| g.db.get(c).has_subtype("equipment")).collect();
    let Some(c) = max_by(&eq, |c| g.db.get(c).cmc as f64) else { return Ok(vec![]) };
    let cmc = g.db.get(c).cmc;
    if cmc <= 2 {
        return Ok(vec![]);
    }
    let label = format!("Stoneforge Mystic ({})", g.db.get(c).name);
    Ok(vec![ability(1.0 + cmc as f64 / 2.0, label, src, sfm_go, c.0 as i64)])
}

fn sfm_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || g.perm(src).tapped || !can_pay(g, p, 1, "W", false) {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_tapping(g, p, &[src], 1, "W")? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    let name = format!("put {} onto the battlefield", g.db.get(c).name);
    if !ability_window(g, p, Some(src), &name, Some(5.0), None)? || !g.player(p).hand.contains(&c) {
        return Ok(true);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    enter(g, p, c, Enter::default())?;
    crate::glog!(g, "  {} puts {} onto the battlefield with Stoneforge Mystic", pname(g, p), g.db.get(c).name);
    Ok(true)
}

/// {1}{G}, {T}: a Food (at end of turn)
fn goose_food(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner
        || g.perm(src).tapped
        || !crate::engine::mana::can_pay_tapping(g, p, &[src], 1, "G")
        || g.player(p).foods > 0
    {
        return Ok(vec![]);
    }
    if post.is_some() {
        return Ok(vec![]);
    }
    Ok(vec![ability(0.9, "Gilded Goose: Food".into(), src, goose_go, 0)])
}

fn goose_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if g.perm(src).tapped || !can_pay(g, p, 1, "G", false) {
        return Ok(false);
    }
    if !pay(g, p, 1, "G", false)?.ok() {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    if ability_window(g, p, Some(src), "a Food", None, None)? {
        make_artifact_tokens(g, p, "Food", 1)?;
    }
    Ok(true)
}

/// {3}{G}: a land becomes an X/X Elemental with trample and haste (X = enchantments you control)
fn spinner(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner || post != Some(false) || !can_pay(g, p, 3, "G", false) {
        return Ok(vec![]);
    }
    let x = spinner_x(g, p);
    if x < 4 || g.player(p).lands.len() < 2 {
        return Ok(vec![]);
    }
    if !super::lands::open_attack(g, p, x, false) {
        return Ok(vec![]);
    }
    Ok(vec![ability(0.5 * x as f64, "Destiny Spinner animates a land".into(), src, spinner_go, x as i64)])
}

pub(crate) fn spinner_x(g: &Game, p: PlayerId) -> i32 {
    g.player(p).perms.iter().filter(|&&m| card_is(g, m, Types::ENCHANTMENT) && !g.perm(m).phased).count() as i32
}

fn spinner_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let x = arg as i32;
    if !can_pay(g, p, 3, "G", false) || g.player(p).lands.len() < 2 {
        return Ok(false);
    }
    if !pay(g, p, 3, "G", false)?.ok() {
        return Ok(false);
    }
    if !ability_window(g, p, Some(src), "animate a land", None, None)? || g.player(p).lands.is_empty() {
        return Ok(true);
    }
    let lands = g.player(p).lands.clone();
    let l = lands.iter().copied().find(|&l| g.perm(l).tapped).unwrap_or(lands[0]);
    super::lands::animate(g, p, l, x, x, &["trample", "haste"], false);
    Ok(true)
}

// ================================================================== Valakut Exploration, Finale, Farseek, Ichormoon
/// at your end step, each card exiled with it that you didn't play goes to the graveyard: 1 damage each
///
/// "if there are cards exiled with this enchantment" is an intervening "if" (CR 603.4): read when the end step begins and
/// again as the ability resolves, never changed before the window (an earlier end-step ability that exiles a card does
/// not make it trigger). In this engine an exiled card that can still be played is held in the hand, so "still exiled" is
/// "still in the hand". The pile keeps only what is still held: `valakut_cleanup` drops the played cards at cleanup.
fn valakut_end(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != crate::engine::hooks::trigger_controller(g, src) {
        return Ok(());
    }
    let exiled = |g: &Game| g.player(p).valakut_cards.iter().any(|c| g.player(p).hand.contains(c));
    if !exiled(g)
        || !trigger_window(g, p, Some(src), "unplayed cards to the graveyard, 1 damage each", None)?
        || !exiled(g)
    {
        return Ok(());
    }
    let held = g.player(p).valakut_cards.clone();
    let mut left = 0;
    for c in held {
        if remove_card(&mut g.player_mut(p).hand, c) {
            g.player_mut(p).gy.push(c);
            left += 1;
        }
    }
    if left > 0 {
        for q in g.opps(p).collect::<Vec<_>>() {
            lose_life(g, q, left, Some(p), "burn", Some(true))?;
        }
    }
    g.player_mut(p).valakut_cards.clear();
    Ok(())
}

/// At p's cleanup step: the cards Valakut Exploration exiled that p played (they are no longer in the hand) leave its
/// pile, so a played card that comes back to the hand later is not counted. The cards still held wait for the next end
/// step of p (CR: playable for as long as they remain exiled). Bookkeeping, outside any trigger.
pub fn valakut_cleanup(g: &mut Game, p: PlayerId) {
    let pl = g.player_mut(p);
    if pl.valakut_cards.is_empty() {
        return;
    }
    let hand = pl.hand.clone();
    pl.valakut_cards.retain(|c| hand.contains(c));
}

/// landfall: exile the top card, playable until end of turn (held in hand)
fn valakut_land(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner || g.player(p).library.is_empty() {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "exile the top card", None)? {
        return Ok(());
    }
    let Some(c) = g.player_mut(p).library.pop() else { return Ok(()) };
    let pl = g.player_mut(p);
    pl.hand.push(c);
    pl.seen.insert(c);
    pl.valakut_cards.push(c);
    Ok(())
}

fn finale_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if total_mana_spell(g, p, _c, false) >= 5 { 60 } else { 0 }
}

/// X = spare mana: a creature with mana value X or less from library or graveyard onto the battlefield; X >= 10:
/// creatures +X/+X and haste
fn finale(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let x = ctx.x;
    let gy: Vec<CardId> =
        g.player(p).gy.iter().copied().filter(|&y| g.db.get(y).creature && g.db.get(y).cmc as i32 <= x).collect();
    // "your library and/or graveyard": a person says which
    let person = crate::human::is_human(g, p);
    let mut from_gy = None;
    if person && !gy.is_empty() {
        let labels: Vec<String> = gy.iter().map(|&y| format!("{} (graveyard)", g.db.get(y).name)).collect();
        let prompt = "Finale of Devastation: put a creature card from your graveyard onto the battlefield?";
        let other = Some("search your library instead");
        from_gy = crate::human::choices::choose(g, p, "pick", prompt, &labels, other, None)?.map(|j| gy[j]);
    }
    let got = match from_gy {
        Some(_) => None,
        None => super::t3::put_creature(g, p, |g, y| g.db.get(y).cmc as i32 <= x, true)?,
    };
    let fallback = || if person { None } else { first_max(&gy, |y| (card_worth(g, p, y, false), g.db.get(y).cmc)) };
    if got.is_none()
        && let Some(y) = from_gy.or_else(fallback)
    {
        remove_card(&mut g.player_mut(p).gy, y);
        enter(g, p, y, Enter::default())?;
    }
    if x >= 10 {
        for m in g.player(p).perms.clone() {
            if g.is_creature(m) {
                super::t3::eot(g, m, x, x);
                g.perm_mut(m).sick = false;
            }
        }
    }
    Ok("gy")
}

/// Nature's Lore and Three Visits: a Forest card (a Forest, or a dual land with the Forest type) onto the battlefield.
/// The land follows its own enters rule (a shock land: pay life or enter tapped; a Triome or a tapped dual: tapped). A
/// person picks the card (or none); the AI takes the one that makes the most colours. Opposition Agent takes it instead.
fn forest_ramp(g: &mut Game, p: PlayerId, c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let is_forest = |g: &Game, x: CardId| {
        let d = g.db.get(x);
        d.land && (&*d.name == "Forest" || d.has_subtype("forest"))
    };
    let name = g.db.get(c).name.to_string();
    let human = crate::human::is_human(g, p);
    let found = if human {
        let prompt = format!("{name}: search your library for a Forest card");
        crate::human::choices::search(g, p, &is_forest, 1, &prompt, true)?.first().copied()
    } else {
        let cs: Vec<CardId> = searchable(g, p).into_iter().filter(|&x| is_forest(g, x)).collect();
        let what = "search for a Forest card";
        if crate::engine::zones::agent_search(g, p, &cs, 1, what, false)? {
            return Ok("gy");
        }
        let best = max_by(&cs, |x| g.db.get(x).tags.str(Tag::C).map_or(0, |s| s.len()) as f64);
        best.filter(|&x| take_found(g, p, x))
    };
    if !human {
        shuffle_library(g, p); // "then shuffle", found or not (a person's search shuffles itself)
    }
    let Some(x) = found else { return Ok("gy") };
    // the land's own enters rule, as `turn::play_land_card` applies it
    crate::glog!(g, "    {} finds {}", name, g.db.get(x).name);
    let how = crate::engine::turn::PutIn::default();
    crate::engine::turn::land_put_in(g, p, x, how)?;
    Ok("gy")
}

fn farseek_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if g.player(p).turns <= 4 { 80 } else { 40 }
}

/// a Plains, Island, Swamp or Mountain card (duals included) onto the battlefield tapped
fn farseek(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    const TYPES: [&str; 4] = ["plains", "island", "swamp", "mountain"];
    let typed = |g: &Game, x: CardId| {
        let d = g.db.get(x);
        d.land && (TYPES.contains(&&*d.name.to_lowercase()) || TYPES.iter().any(|t| d.has_subtype(t)))
    };
    let prompt = "Farseek: put a Plains, Island, Swamp or Mountain card onto the battlefield tapped";
    let got = crate::engine::zones::search_cards(g, p, 1, prompt, &typed, &mut |g, cs| {
        max_by(cs, |x| g.db.get(x).tags.str(Tag::C).map_or(0, |s| s.len()) as f64).into_iter().collect()
    })?;
    for x in got {
        crate::engine::turn::land_put_in(g, p, x, crate::engine::turn::PutIn { tapped: true, ..Default::default() })?;
        crate::glog!(g, "    Farseek finds {}", g.db.get(x).name);
    }
    Ok("gy")
}

/// each noncreature spell you cast proliferates
fn ichor(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let d = g.db.get(c);
    if caster == g.perm(src).owner
        && !d.creature
        && !d.land
        && trigger_window(g, caster, Some(src), "proliferate", None)?
    {
        super::common::proliferate(g, caster, 1)?;
    }
    Ok(())
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    for name in ["Goblin Rabblemaster", "Legion Warboss"] {
        let c = r.card(db, name)?;
        c.upkeep = Some(goblin_maker);
        at_once(c, Event::Upkeep, false);
    }
    r.card(db, super::t1::ADANTO)?.land_options = Some(adanto);
    r.card(db, "Shadowspear")?.options = Some(shadowspear);
    let c = r.card(db, "Sakura-Tribe Elder")?;
    c.blocks = Some(ste_block);
    at_once(c, Event::Blocks, true);
    c.options = Some(ste_eot);
    let c = r.card(db, "Springbloom Druid")?;
    c.etb = Some(springbloom);
    at_once(c, Event::Etb, false);
    let c = r.card(db, "Knight of the White Orchid")?;
    c.etb = Some(kotwo);
    at_once(c, Event::Etb, false);
    r.card(db, "Woe Strider")?.gy_options = Some(woe_escape);
    // crew, flash in combat, evoke, dash, casualty, overload
    let c = r.card(db, "Esika's Chariot")?;
    c.crew = Some(crew);
    at_once(c, Event::Crew, true);
    c.attack = Some(chariot_copy);
    c.etb = Some(chariot_cats);
    let c = r.card(db, "Embercleave")?;
    c.hand_attack = Some(cleave_flash);
    c.prio = Some(no_prio);
    r.card(db, "The Wandering Emperor")?.hand_defend = Some(emperor_flash);
    r.card(db, "Solitude")?.hand_options = Some(solitude_evoke);
    let c = r.card(db, "Ragavan, Nimble Pilferer")?;
    c.hand_options = Some(ragavan_dash);
    c.end_step = Some(ragavan_back);
    let c = r.card(db, "Ob Nixilis, the Adversary")?;
    c.etb = Some(obnix_casualty);
    at_once(c, Event::Etb, true);
    let c = r.card(db, "Winds of Abandon")?;
    c.resolve = Some(winds);
    c.prio = Some(winds_prio);
    // level up, adapt
    let c = r.card(db, "Joraga Treespeaker")?;
    c.options = Some(joraga);
    c.dyn_mana_perm = Some(joraga_mana);
    c.extra_mana = Some(joraga_elves);
    r.card(db, "Incubation Druid")?.options = Some(adapt);
    // harmonize, bargain, improvise, transmute, cycling
    r.card(db, "Nature's Rhythm")?.gy_options = Some(harmonize);
    r.card(db, "Hullbreaker Horror")?.cast = Some(hullbreaker_cast);
    let c = r.card(db, "Beseech the Mirror")?;
    c.resolve = Some(beseech);
    c.self_cast = Some(beseech_bargain);
    c.prio = Some(fifty);
    let c = r.card(db, "Whir of Invention")?;
    c.resolve = Some(whir);
    c.prio = Some(whir_prio);
    let c = r.card(db, "Transmute Artifact")?;
    c.resolve = Some(transmute);
    c.prio = Some(transmute_prio);
    r.card(db, "Unearth")?.hand_options = Some(unearth_cycle);
    r.card(db, "Wishclaw Talisman")?.options = Some(wishclaw);
    r.card(db, "Aura of Silence")?.options = Some(aura_silence);
    let c = r.card(db, "Soul-Guide Lantern")?;
    c.etb = Some(lantern_etb);
    c.options = Some(lantern_draw);
    // blocking rules
    let c = r.card(db, "Silent Arbiter")?;
    c.blocks = Some(arbiter_block);
    at_once(c, Event::Blocks, true);
    let c = r.card(db, "Archangel of Tithes")?;
    c.blocks = Some(tithes_block);
    at_once(c, Event::Blocks, true);
    r.card(db, "Norn's Annex")?.attack_tax = Some(annex_tax);
    r.card(db, "Syr Konrad, the Grim")?.cards_to_gy = Some(konrad_mill);
    let c = r.card(db, "Glimpse of Nature")?;
    c.resolve = Some(glimpse);
    c.prio = Some(glimpse_prio);
    r.card(db, "Chatterfang, Squirrel General")?.options = Some(fang);
    // Detention Sphere (replaces common's O-Ring), Eldrazi Displacer, Charming Prince
    let c = r.card(db, "Detention Sphere")?;
    c.etb = Some(dsphere);
    at_once(c, Event::Etb, false);
    c.leaves = Some(dsphere_back);
    at_once(c, Event::Leaves, true);
    r.card(db, "Eldrazi Displacer")?.options = Some(displacer);
    let c = r.card(db, "Charming Prince")?;
    c.etb = Some(prince);
    // pumps
    r.card(db, "Battle Cry Goblin")?.options = Some(bcg_pump);
    let c = r.card(db, "Purphoros, God of the Forge")?;
    c.etb = Some(purph_on);
    c.options = Some(purph_pump);
    c.grant_kw = Some(purph_ind);
    r.card(db, "Scourge of Valkas")?.options = Some(scourge_fire);
    r.card(db, "Resplendent Angel")?.options = Some(resplendent_pump);
    let c = r.card(db, "Rionya, Fire Dancer")?;
    c.combat_start = Some(rionya_x);
    c.end_step = Some(rionya_exile);
    // Stoneforge Mystic, Gilded Goose, Destiny Spinner
    r.card(db, "Stoneforge Mystic")?.options = Some(sfm_put);
    r.card(db, "Gilded Goose")?.options = Some(goose_food);
    r.card(db, "Destiny Spinner")?.options = Some(spinner);
    // Valakut Exploration, Finale, Farseek, Ichormoon Gauntlet
    let c = r.card(db, "Valakut Exploration")?;
    c.end_step = Some(valakut_end);
    c.landfall = Some(valakut_land);
    let c = r.card(db, "Finale of Devastation")?;
    c.resolve = Some(finale);
    c.prio = Some(finale_prio);
    let c = r.card(db, "Farseek")?;
    c.resolve = Some(farseek);
    c.prio = Some(farseek_prio);
    for name in ["Nature's Lore", "Three Visits"] {
        let c = r.card(db, name)?;
        c.resolve = Some(forest_ramp);
        if name == "Three Visits" {
            c.prio = Some(farseek_prio); // Nature's Lore keeps the pool's own ramp priority (its `lr` tag)
        }
    }
    r.card(db, "Ichormoon Gauntlet")?.cast = Some(ichor);
    Ok(())
}
