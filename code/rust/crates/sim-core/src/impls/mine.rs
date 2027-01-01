//! Python's `cards/impl/mine.py`: card code of your decks. Ported so far (M5): Sauron's cards (the Ring, Sauron, the
//! Necromancer, Kefka, Urabrask, the Avengers, Vraska, Barad-dûr, Bloodsoaked Insight, Kaervek, the Underworld Breach
//! line with Brain Freeze and Grapeshot), Kindred Discovery and Old Fat Spider's chapter II, which the engine reaches
//! through `cardcode.rs`. Also ais.py's `breach_gc_options` (Breach escapes, Panoptic Mirror, Lion's Eye Diamond,
//! Bolas's Citadel), which every deck reaches.

use super::lands::{can_pay_without, pay_without};
use super::partials::at_once;
use crate::ai::brain::{Situation, card_utility};
use crate::ai::decks::{breach_candidates, wipe_eval};
use crate::cards::{CardDb, Types};
use crate::engine::cast::{cast_card, cast_spell_copy, castable, casts_this_turn, discard_worst, is_casts, magecraft};
use crate::engine::choice::{Slot, Spec, Tgt, TrigChoice};
use crate::engine::combat::{attack_restrictions, blocked, has_haste, kw};
use crate::engine::cost::Cost;
use crate::engine::hooks::fire_trigger;
use crate::engine::life::{check_state, lose_life, prevents_damage};
use crate::engine::mana::{
    Source, Unit, can_pay, can_pay_price, can_pay_spell, cost_of, pay, pay_price, pay_spell, restr_ok, total_mana,
    total_mana_spell,
};
use crate::engine::pool::Kind;
use crate::engine::pool::Restr;
use crate::engine::removal::{apply_removal, legal_targets};
use crate::engine::repl;
use crate::engine::stack::cast_window;
use crate::engine::stack::{ability_run, ability_window, ability_window_card, equip_to, target_window, trigger_window};
use crate::engine::tutors::card_worth;
use crate::engine::values::{
    card_name, card_tag, chasm, commander_out, epow, equipped, etgh, find, has, has_type, indestructible,
    protected_from, ptypes, pval, stopped, threat, untargetable,
};
use crate::engine::zones::{
    Enter, TOKEN_CAP, Tokens, Zone, amass, die, discard_cards, discard_index, draw, enter, enter_token_copy,
    exiled_from_bf, leave, make_tokens, max_by, mill, min_by, to_zone_card,
};
use crate::flow::Res;
use crate::hooks::{Action, Call, Event, Opt, Registry, Src};
use crate::human::{cards, choices, human_of};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::line_check::Takes;
use crate::impls::t45_urdragon_combos::{garth_line_alive, ready_garth, scion_seat};
use crate::pysum::PySum;
use crate::satsum::SatSum;
use crate::state::{Ctx, DataKey, Game, Val};
use crate::sym::{Sym, intern};
use crate::tag::Tag;
use indexmap::IndexMap;

// ------------------------------------------------------------------ helpers
/// the first of xs with the highest key (Python's `max(xs, key=..)` for keys compared in order)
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

fn is_creature_card(g: &Game, c: CardId) -> bool {
    g.db.get(c).creature
}

/// remove the first copy of c from a card list
fn remove_card(xs: &mut Vec<CardId>, c: CardId) -> bool {
    match xs.iter().position(|&x| x == c) {
        Some(i) => {
            xs.remove(i);
            true
        }
        None => false,
    }
}

// ======================================================== the Ring (emblem)
/// mine.ring_bearer: p's Ring-bearer, while it is on p's battlefield and not phased out
pub fn ring_bearer(g: &Game, p: PlayerId) -> Option<PermId> {
    let m = g.player(p).ring_bearer?;
    let x = g.perm(m);
    (x.on_bf && x.owner == p && !x.phased).then_some(m)
}

/// mine.ring_level
pub fn ring_level(g: &Game, p: PlayerId) -> u32 {
    g.player(p).ring_level
}

/// mine.is_legendary: a legendary card (face up: a face-down permanent has no supertype, CR 708.2), or (the Ring) your
/// Ring-bearer
pub fn is_legendary(g: &Game, m: PermId) -> bool {
    if card_tag(g, m, Tag::Leg) && !g.perm(m).exc.not_legendary && !g.perm(m).data.truthy(DataKey::Facedown) {
        return true;
    }
    let o = g.perm(m).owner;
    ring_level(g, o) >= 1 && ring_bearer(g, o) == Some(m)
}

/// mine.ring_tempt: the Ring tempts you: the emblem gains its next ability, you choose a Ring-bearer (the Army first:
/// it is the threat, and legendary it turns Champion's Helm on), then the 'tempts you' / 'choose a Ring-bearer'
/// triggers. A person chooses the Ring-bearer and answers Call of the Ring and Sauron.
pub fn ring_tempt(g: &mut Game, p: PlayerId) -> Res {
    let lvl = (ring_level(g, p) + 1).min(4);
    g.player_mut(p).ring_level = lvl;
    let cr: Vec<PermId> =
        g.player(p).perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).phased).collect();
    let hum = human_of(g, p).is_some();
    if !cr.is_empty() {
        let b = if hum {
            choices::ring_bearer(g, p, &cr)?
        } else {
            first_max(&cr, |m| (g.perm(m).army, epow(g, m) as f64 + 2.0 * etgh(g, m) as f64 / 5.0)).unwrap()
        };
        g.player_mut(p).ring_bearer = Some(b);
        crate::glog!(g, "    The Ring tempts {} (level {lvl}): Ring-bearer {}", g.player(p).name, g.perm(b).name);
        crate::impls::blue_cards::gandalf_draw(g, p, b)?; // Gandalf, Friend of the Shire
        for _ in find(g, p, Tag::Callring) {
            // Call of the Ring: you may pay 2 life to draw a card (not from an empty library)
            if hum {
                if crate::engine::mana::can_pay_life(g, p, 2)
                    && choices::yes_no(g, p, "Call of the Ring: pay 2 life to draw a card?")?
                {
                    lose_life(g, p, 2, Some(p), "other", None)?;
                    draw(g, p, 1, false)?;
                }
            } else if g.player(p).life > 10 && !g.player(p).library.is_empty() {
                lose_life(g, p, 2, Some(p), "other", None)?;
                draw(g, p, 1, false)?;
            }
        }
    }
    if hum && !find(g, p, Tag::Sauron).is_empty() {
        let q = format!("Sauron: discard your hand ({} cards) and draw four?", crate::engine::values::hand_count(g, p));
        if choices::yes_no(g, p, &q)? {
            let hand = g.player(p).hand.clone();
            discard_cards(g, p, &hand)?;
            draw(g, p, 4, false)?;
            crate::glog!(g, "    {} discards the hand and draws four (Sauron)", g.player(p).name);
        }
    } else if !find(g, p, Tag::Sauron).is_empty() && g.player(p).hand.len() <= 3 && crate::ai::guards::may_draw(g, p, 4)
    {
        // Sauron, the Dark Lord: you may discard your hand, then draw four (not when that would draw from an empty
        // library)
        let hand = g.player(p).hand.clone();
        discard_cards(g, p, &hand)?;
        draw(g, p, 4, false)?;
        crate::glog!(g, "    {} discards the hand and draws four (Sauron)", g.player(p).name);
    }
    Ok(())
}

/// m is p's Ring-bearer, the Ring is at level 2 and p's library is empty: attacking would loot from an empty library
/// and lose the game, so m stays home
pub fn ring_loot_decks(g: &Game, p: PlayerId, m: PermId) -> bool {
    ring_level(g, p) >= 2 && ring_bearer(g, p) == Some(m) && g.player(p).library.is_empty()
}

/// mine.ring_attack: level 2: whenever your Ring-bearer attacks, draw a card, then discard a card
pub fn ring_attack(g: &mut Game, p: PlayerId, atk: &[PermId]) -> Res {
    if let Some(b) = ring_bearer(g, p)
        && atk.contains(&b)
        && ring_level(g, p) >= 2
    {
        draw(g, p, 1, false)?;
        discard_worst(g, p, 1)?;
    }
    Ok(())
}

/// mine.ring_unblockable: level 1: your Ring-bearer can't be blocked by creatures with greater power
pub fn ring_unblockable(g: &Game, b: PermId, a: PermId) -> bool {
    let o = g.perm(a).owner;
    ring_level(g, o) >= 1 && ring_bearer(g, o) == Some(a) && epow(g, b) > epow(g, a)
}

/// mine.ring_blocked: level 3: a creature blocking your Ring-bearer is sacrificed at end of combat
pub fn ring_blocked(g: &Game, p: PlayerId, a: PermId, _b: PermId) -> bool {
    ring_level(g, p) >= 3 && ring_bearer(g, p) == Some(a)
}

/// mine.ring_damage: level 4: your Ring-bearer's combat damage to a player makes each opponent lose 3 life
pub fn ring_damage(g: &mut Game, p: PlayerId, a: PermId, _d: PlayerId) -> Res {
    if ring_level(g, p) >= 4 && ring_bearer(g, p) == Some(a) {
        for q in g.opps(p).collect::<Vec<_>>() {
            lose_life(g, q, 3, Some(p), "drain", None)?;
        }
    }
    Ok(())
}

/// Sauron's target as the attack trigger goes on the stack: a creature card of p's graveyard
pub fn necromancer_target(g: &mut Game, p: PlayerId) -> Res<Option<CardId>> {
    let cs: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| is_creature_card(g, c)).collect();
    if cs.is_empty() {
        return Ok(None);
    }
    let mut c = first_max(&cs, |c| card_worth(g, p, c, true) + g.db.get(c).pow as f64).unwrap();
    if crate::human::is_human(g, p) && cs.len() > 1 {
        // "exile target creature card from your graveyard": a person picks the target (not a "may": one is exiled)
        let labels: Vec<String> = cs.iter().map(|&x| crate::human::choices::card_label(g, x)).collect();
        let pr = "Sauron, the Necromancer: exile which creature card from your graveyard (an attacking 3/3 copy)?";
        c = cs[crate::human::choices::choose_one(g, p, "target", pr, &labels)?];
    }
    Ok(Some(c))
}

// ======================================================== Sauron, the Necromancer
/// mine.necromancer_attack: menace; attacking exiles your best graveyard creature (a person picks it) for a tapped
/// attacking token copy (a 3/3 black Wraith with menace, its abilities kept), exiled at end step unless Sauron is your
/// Ring-bearer
pub fn necromancer_attack(g: &mut Game, p: PlayerId, src: PermId, c: CardId) -> Res<Vec<PermId>> {
    if !g.player(p).gy.contains(&c) {
        return Ok(vec![]); // its target left the graveyard
    }
    let pl = g.player_mut(p);
    remove_card(&mut pl.gy, c);
    pl.exile.push(c);
    let Some(t) = enter_token_copy(g, p, c)? else { return Ok(vec![]) };
    let name = intern(&format!("Wraith ({})", g.db.get(c).name));
    let temp = ring_bearer(g, p) != Some(src);
    let x = g.perm_mut(t);
    (x.pow, x.tgh, x.plus, x.tapped, x.sick) = (3, 3, 0, true, false);
    x.name = name;
    if !x.eot_kw.contains(&"menace") {
        x.eot_kw.push("menace");
    }
    x.temp = temp;
    Ok(vec![t])
}

// ======================================================== Kindred Discovery
/// mine.orcish: an Army, Goblin or Orc
fn orcish(g: &Game, m: PermId) -> bool {
    g.perm(m).army || (g.perm(m).cd.is_some() && (has_type(g, m, "orc") || has_type(g, m, "goblin")))
}

/// mine.kindred_match: is m of the type Kindred Discovery named (Orc: Orcs and Orc Armies)
fn kindred_match(g: &Game, src: PermId, m: PermId) -> bool {
    let t = match g.perm(src).data.get(DataKey::Ctype) {
        Some(Val::Str(s)) => *s,
        _ => "orc",
    };
    if t == "orc" { orcish(g, m) } else { has_type(g, m, t) }
}

/// mine.kindred_enter: a creature of the named type entered without going through `enter` (an Orc Army)
pub fn kindred_enter(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    for src in find(g, p, Tag::Kindred) {
        if kindred_match(g, src, m) {
            draw(g, p, 1, false)?;
        }
    }
    Ok(())
}

/// names a creature type as it enters (Orc for Sauron: Orc Armies count): draws whenever a creature of that type you
/// control enters
fn kindred_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m != src
        && g.perm(m).owner == o
        && g.is_creature(m)
        && kindred_match(g, src, m)
        && trigger_window(g, o, Some(src), "draw a card", None)?
    {
        draw(g, o, 1, false)?;
    }
    Ok(())
}

/// ... or attacks
fn kindred_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if p == g.perm(src).owner {
        let n = atk.iter().filter(|&&m| kindred_match(g, src, m)).count();
        if n > 0 && trigger_window(g, p, Some(src), &format!("draw {n}"), None)? {
            draw(g, p, n as u32, false)?;
        }
    }
    Ok(vec![])
}

// ======================================================== attack triggers: Iron Man, War Machine
/// mine.modified: counters, Equipment or an Aura on it
fn modified(g: &Game, m: PermId) -> bool {
    let o = g.perm(m).owner;
    g.perm(m).plus != 0
        || g.player(o).perms.iter().any(|&e| g.perm(e).attached == Some(m))
        || g.auras.iter().any(|&a| {
            let x = g.perm(a);
            x.attached == Some(m) && x.on_bf && !x.phased // common.auras_on
        })
}

/// flying; a +1/+1 counter on the Army per card you draw; attacking gives your other attacking modified creatures
/// flying
fn ironman(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if g.perm(src).owner == p
        && atk.contains(&src)
        && atk.iter().any(|&m| m != src && modified(g, m))
        && trigger_window(g, p, Some(src), "modified attackers gain flying", None)?
    {
        for &m in atk {
            if m != src && modified(g, m) && !g.perm(m).eot_kw.contains(&"flying") {
                g.perm_mut(m).eot_kw.push("flying");
            }
        }
    }
    Ok(vec![])
}

/// flying; attacking gives your attacking modified creatures double strike
fn warmachine(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if g.perm(src).owner == p
        && atk.contains(&src)
        && atk.iter().any(|&m| modified(g, m))
        && trigger_window(g, p, Some(src), "modified attackers gain double strike", None)?
    {
        for &m in atk {
            if modified(g, m) && !g.perm(m).eot_kw.contains(&"double strike") {
                g.perm_mut(m).eot_kw.push("double strike");
            }
        }
    }
    Ok(vec![])
}

// ======================================================== Kaervek the Merciless
/// mine.kaervek: an opponent casts a spell: damage equal to its mana value to any target (the best creature it kills,
/// else the lowest life total). A person picks the target.
pub fn kaervek(g: &mut Game, k: PlayerId, _caster: PlayerId, c: CardId, src: PermId) -> Res {
    let n = g.db.get(c).cmc as i32;
    if n <= 0 {
        return Ok(());
    }
    if human_of(g, k).is_some() {
        let by = choices::by(g, Some(src));
        return choices::deal_damage_by(g, k, n, "Kaervek the Merciless", "triggers", by);
    }
    let opps: Vec<PlayerId> = g.opps(k).collect();
    let cr: Vec<PermId> = opps
        .iter()
        .flat_map(|&q| g.player(q).perms.iter().copied())
        .filter(|&m| g.is_creature(m) && !untargetable(g, m) && etgh(g, m) <= n)
        .collect();
    let best = max_by(&cr, |m| pval(g, m));
    if let Some(b) = best
        && pval(g, b) >= 4.0
    {
        crate::engine::life::removal_damage(g, k, Some(src), b, n, None)?;
    } else if let Some(q) = crate::engine::life::lowest_face(g, &crate::engine::choice::target_opps(g, k)) {
        lose_life(g, q, n, Some(k), "triggers", None)?;
    }
    Ok(())
}

// ======================================================== Vision, Synthezoid Avenger
/// flying; each spell cast outside its caster's turn: phases out if it threatens Vision, else a +1/+1 counter
fn vision(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let o = g.perm(src).owner;
    if g.active == Some(caster) || g.perm(src).phased || !g.perm(src).on_bf {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "phase out, or a +1/+1 counter", None)? {
        return Ok(());
    }
    if !g.perm(src).on_bf {
        return Ok(());
    }
    if human_of(g, o).is_some() {
        // "choose one": the person picks the counter or phasing out
        if crate::human::triggers_t1::vision_phases_out(g, o)? {
            g.perm_mut(src).phased = true;
            if !g.control_links.is_empty() {
                crate::engine::control::end_links(g);
            }
        } else {
            repl::put_plus(g, src, 1);
        }
        return Ok(());
    }
    let target = match &g.cur_cast {
        Some((cc, ctx, _)) if *cc == c => ctx.target,
        _ => None,
    };
    if caster != o && (target == Some(src) || g.db.get(c).tag(Tag::Wipe)) {
        g.perm_mut(src).phased = true;
        if !g.control_links.is_empty() {
            crate::engine::control::end_links(g);
        }
    } else {
        repl::put_plus(g, src, 1);
    }
    Ok(())
}

// ======================================================== Scarlet Witch
/// flying; combat damage to a player exiles the top two, then casts the best Hero or noncreature card exiled with her
/// for free. A person chooses the card (or none).
fn witch(g: &mut Game, src: Src, p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if a != src {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "exile the top two, cast one free", None)? {
        return Ok(());
    }
    let n = g.player(p).library.len().min(2);
    let mut top = vec![];
    for _ in 0..n {
        top.push(g.player_mut(p).library.pop().unwrap());
    }
    let mut held: Vec<CardId> = match g.perm(src).data.get(DataKey::Witch) {
        Some(Val::List(v)) => v.iter().filter_map(|x| if let Val::Card(c) = x { Some(*c) } else { None }).collect(),
        _ => vec![],
    };
    held.extend(&top);
    g.player_mut(p).exile.extend(&top);
    let ok: Vec<CardId> = held
        .iter()
        .copied()
        .filter(|&c| {
            let d = g.db.get(c);
            g.player(p).exile.contains(&c)
                && !d.land
                && (!d.creature || d.has_subtype("hero"))
                && !crate::engine::cast::ai_wastes_free_cast(g, p, c)
        })
        .collect();
    let save = |g: &mut Game, held: &[CardId]| {
        g.perm_mut(src).data.set(DataKey::Witch, Val::List(held.iter().map(|&c| Val::Card(c)).collect()));
    };
    if ok.is_empty() {
        save(g, &held);
        return Ok(());
    }
    let mut c = max_by(&ok, |c| card_worth(g, p, c, false)).unwrap();
    if human_of(g, p).is_some() {
        let labels: Vec<String> = ok.iter().map(|&x| g.db.get(x).name.to_string()).collect();
        let prompt = "Scarlet Witch: cast a spell from among the cards exiled with her, free?";
        let Some(k) = choices::choose(g, p, "choose", prompt, &labels, Some("cast nothing"), None)? else {
            save(g, &held);
            return Ok(());
        };
        c = ok[k];
    }
    // a person chooses the spell's target (and any cost it asks before it is cast); the AI's pick is `spell_targets`
    let mut human_cast = None;
    if human_of(g, p).is_some() {
        match crate::human::triggers_t1::free_cast(g, p, c)? {
            Some(x) => human_cast = Some(x),
            None => {
                save(g, &held); // cancelled (or nothing to target): it stays exiled with her
                return Ok(());
            }
        }
    }
    let (ctx, costs) = match human_cast {
        Some((ctx, costs)) => (ctx, Some(costs)),
        None => (crate::engine::cast::spell_targets(g, p, c, None), None),
    };
    let mut rest = held.clone();
    remove_card(&mut rest, c);
    // not cast, it stays exiled with her
    let cast = crate::engine::cast::cast_held(g, p, c, "lib", "exile", ctx, |h| {
        // (a cost increase is still paid, CR 601.2f, 118.9d; unpaid, it stays exiled with her)
        if !crate::engine::cast::pay_free_resolving(h, p, c, "exile")?.ok() {
            return Ok(false);
        }
        h.player_mut(p).exile.take(c);
        save(h, &rest);
        crate::glog!(h, "    Scarlet Witch: {} casts {} free", h.player(p).name, h.db.get(c).name);
        if let Some(costs) = &costs {
            crate::human::specs::pay_costs(h, p, c, costs)?;
        }
        Ok(true)
    })?;
    if !cast.was_cast() {
        save(g, &held);
    }
    Ok(())
}

// ======================================================== Vraska, Betrayal's Sting
/// mine._pw_once: no loyalty ability used this turn
pub fn pw_once(g: &Game, src: PermId) -> bool {
    !matches!(g.perm(src).data.get(DataKey::Act), Some(Val::Stamp(s)) if *s == g.turn_stamp())
}

/// mine._pw_use: pay the loyalty cost; at zero loyalty it goes to the graveyard
pub fn pw_use(g: &mut Game, src: PermId, cost: i32) -> Res<bool> {
    let st = g.turn_stamp();
    let x = g.perm_mut(src);
    x.data.set(DataKey::Act, Val::Stamp(st));
    let l = x.loyalty.unwrap_or(0) + cost;
    x.loyalty = Some(l);
    if l <= 0 {
        leave(g, src)?;
        to_zone_card(g, src, Zone::Gy);
        return Ok(false);
    }
    Ok(true)
}

/// loyalty 6: 0 draws, costs 1 life and proliferates (opponents' poison included); -2 turns the best opposing creature
/// into a Treasure; -9 sets a player to nine poison
fn vraska(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if p != x.owner || post.is_none() || x.phased || x.loyalty.is_none() || !pw_once(g, src) {
        return Ok(vec![]);
    }
    let loyalty = x.loyalty.unwrap();
    let mut out = vec![Opt {
        utility: if g.player(p).life > 10 { 2.0 } else { 0.5 },
        label: "Vraska 0 (draw, proliferate)".into(),
        act: Some(Action::Ability { src, f: vraska_zero, arg: 0 }),
    }];
    let cr: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| g.is_creature(m) && !untargetable(g, m))
        .collect();
    if !cr.is_empty() && loyalty >= 2 {
        let t = max_by(&cr, |m| pval(g, m)).unwrap();
        out.push(Opt {
            utility: pval(g, t) - 2.0,
            label: format!("Vraska -2 -> {}", g.perm(t).name),
            act: Some(Action::Ability { src, f: vraska_minus2, arg: t.0 as i64 }),
        });
    }
    if loyalty >= 9 {
        let opps = crate::engine::choice::target_opps(g, p);
        if let Some(q) = max_by(&opps, |o| threat(g, p, o)) {
            out.push(Opt {
                utility: 12.0,
                label: format!("Vraska -9 -> {}", g.player(q).name),
                act: Some(Action::Ability { src, f: vraska_minus9, arg: q.0 as i64 }),
            });
        }
    }
    Ok(out)
}

fn vraska_zero(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !pw_once(g, src) {
        return Ok(false);
    }
    pw_use(g, src, 0)?;
    if ability_window(g, p, Some(src), "0", None, None)? {
        draw(g, p, 1, false)?;
        lose_life(g, p, 1, Some(p), "other", None)?;
        proliferate_all(g, p)?;
    }
    Ok(true)
}

fn vraska_minus2(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let t = PermId(arg as u32);
    if !pw_once(g, src) || !g.perm(t).on_bf {
        return Ok(false);
    }
    let cd = g.perm(src).cd.unwrap();
    pw_use(g, src, -2)?;
    crate::glog!(g, "  {} uses Vraska -2: {} becomes a Treasure", g.player(p).name, g.perm(t).name);
    let mut t = t;
    if crate::engine::stack::ability_window_card(
        g,
        p,
        cd,
        "-2",
        None,
        crate::engine::stack::aim(&mut t, crate::engine::stack::rule::creature),
    )? && g.perm(t).on_bf
    {
        // the card itself goes nowhere (Python: leave without to_zone_card)
        let q = g.perm(t).owner;
        leave(g, t)?;
        g.player_mut(q).treasures += 1;
    }
    Ok(true)
}

fn vraska_minus9(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let q = PlayerId(arg as u8);
    if !pw_once(g, src) {
        return Ok(false);
    }
    let cd = g.perm(src).cd.unwrap();
    pw_use(g, src, -9)?;
    if !crate::engine::stack::ability_window_card(g, p, cd, "-9", Some(10.0), None)? {
        return Ok(true);
    }
    if repl::poison_ok(g, q) {
        let pl = g.player_mut(q);
        pl.poison = pl.poison.max(9);
    }
    crate::glog!(g, "  {} uses Vraska -9: {} has nine poison counters", g.player(p).name, g.player(q).name);
    Ok(true)
}

/// mine.proliferate_all: proliferate: your Army and other creatures' +1/+1 counters, your loyalty, opponents' poison
/// and -1/-1 counters
pub fn proliferate_all(g: &mut Game, p: PlayerId) -> Res {
    if crate::human::is_human(g, p) {
        return crate::impls::common::proliferate(g, p, 1); // a person chooses (rule 701.27: `human::proliferate`); Tekuthal too
    }
    for m in g.player(p).perms.clone() {
        if g.perm(m).phased {
            continue;
        }
        if g.perm(m).plus > 0 {
            repl::put_plus(g, m, 1);
        }
        let walker = crate::engine::values::ptypes(g, m).has(Types::PLANESWALKER);
        if walker && let Some(l) = g.perm(m).loyalty {
            let k = repl::counters(g, p, repl::On::Perm(m), repl::Ctr::Loyalty, 1, repl::Path::ALL);
            g.perm_mut(m).loyalty = Some(l + k);
        }
    }
    // a +1/+1 counter on a land that is no creature
    for l in g.player(p).lands.clone() {
        if g.perm(l).plus > 0 && !g.perm(l).phased && !g.player(p).perms.contains(&l) {
            repl::put_plus(g, l, 1);
        }
    }
    let mut shrunk = vec![];
    for q in g.opps(p).collect::<Vec<_>>() {
        if g.player(q).poison > 0 {
            repl::give_poison(g, p, q, 1, repl::Path::POISON); // Melira, Vorinclex
        }
        for m in g.player(q).perms.clone() {
            if g.is_creature(m) && g.perm(m).plus < 0 {
                if repl::put_counters(g, p, m, -1) == 0 {
                    continue; // Melira, Solemnity
                }
                shrunk.push(m);
            }
        }
    }
    crate::engine::life::die_without_toughness(g, &shrunk)?; // all the counters first, then the deaths together
    check_state(g)
}

// ======================================================== Barad-dûr
/// enters tapped without a legendary creature; {T}: {B}; {X}{X}{B}, {T}: amass Orcs X after a creature died
fn baraddur(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(l).tapped || post.is_none() || g.died_turn != Some(g.turn_stamp()) {
        return Ok(vec![]);
    }
    let mut x = 0u32;
    while can_pay_without(g, p, l, 2 * (x + 1), "B") {
        x += 1;
    }
    if x < 1 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.0 + x as f64,
        label: format!("Barad-dûr (amass {x})"),
        act: Some(Action::Plan { f: baraddur_go, arg: ((x as i64) << 32) | l.0 as i64 }),
    }])
}

fn baraddur_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (l, x) = (PermId(arg as u32), (arg >> 32) as u32);
    if g.perm(l).tapped || !pay_without(g, p, l, 2 * x, "B")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    crate::glog!(g, "  {} uses Barad-dûr: amass Orcs {x}", g.player(p).name);
    let cd = g.perm(l).card();
    crate::engine::stack::ability_run_w(
        g,
        p,
        None,
        Some(cd),
        &format!("amass Orcs {x}"),
        None,
        None,
        x as f64,
        |g, _| amass(g, p, x as i32),
    )?;
    Ok(true)
}

// ======================================================== Bloodsoaked Insight // Sanguine Morass
/// mine.insight_cost: {5}, {1} less per life opponents lost this turn
pub fn insight_cost(g: &Game, p: PlayerId) -> u32 {
    let st = g.turn_stamp();
    let lost: i32 = g.opps(p).filter_map(|q| g.player(q).lost_turn.filter(|x| x.0 == st).map(|x| x.1)).sum();
    (5 - lost).max(0) as u32
}

/// what Bloodsoaked Insight costs p now with these two symbols: {5}, the increases, then {1} less for each life
/// opponents lost this turn (601.2f)
pub(crate) fn insight_price(g: &Game, p: PlayerId, c: CardId, pips: &str) -> Cost {
    let floor = match g.hooks.is_empty() {
        true => 0,
        false => crate::engine::hooks::max_min_cost(g, p, c) as u32,
    };
    crate::engine::mana::named_cost(g, p, c, 5, pips).reduced(5 - insight_cost(g, p), floor)
}

/// cast the front face ({5}{B/R}{B/R}, {1} less per life opponents lost this turn): the top three of an opponent's
/// library, playable until the end of your next turn; otherwise it is a land (Sanguine Morass)
fn insight(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || !g.player(p).hand.contains(&c) || g.active != Some(p) {
        return Ok(vec![]);
    }
    let gn = insight_cost(g, p);
    if gn > 2 || !crate::engine::mana::can_pay_cast(g, p, c, gn + 1, "B") {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 3.5 - gn as f64,
        label: "Bloodsoaked Insight".into(),
        act: Some(Action::Plan { f: insight_go, arg: ((gn as i64) << 32) | c.0 as i64 }),
    }])
}

fn insight_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, gn) = (CardId(arg as u16), (arg >> 32) as u32);
    if !g.player(p).hand.contains(&c) || !crate::engine::mana::can_pay_cast(g, p, c, gn + 1, "B") {
        return Ok(false);
    }
    if !crate::engine::mana::pay_cast(g, p, c, gn + 1, "B")?.checked() {
        return Ok(false);
    }
    let opps = crate::engine::values::target_opponents(g, p, g.db.get(c).colors);
    let Some(q) = max_by(&opps, |o| g.player(o).library.len() as f64) else { return Ok(false) };
    remove_card(&mut g.player_mut(p).hand, c);
    g.player_mut(p).spells_this_turn += 1;
    let aimed = Ctx { face: Some(q), ..Ctx::default() };
    let Some((who, now)) = crate::engine::stack::cast_window(g, p, c, "hand", aimed, 4.0, vec![])? else {
        return Ok(true);
    };
    g.player_mut(p).gy.push(c);
    // "target opponent", of whoever controls it now
    let Some(q) = now.face.filter(|&q| crate::engine::values::may_target_player(g, who, q, g.db.get(c).colors)) else {
        return Ok(true);
    };
    let n = g.player(q).library.len().min(3);
    let mut top = vec![];
    for _ in 0..n {
        top.push(g.player_mut(q).library.pop().unwrap());
    }
    let pl = g.player_mut(who);
    pl.hand.extend(&top);
    let until = pl.turns + 1;
    pl.impulse_long.extend(top.iter().map(|&x| (x, until)));
    pl.any_type_ids.extend(top.iter().copied()); // "mana of any type can be spent to cast it"
    if g.log.is_some() {
        let names: Vec<&str> = top.iter().map(|&x| &*g.db.get(x).name).collect();
        crate::glog!(
            g,
            "  {} casts Bloodsoaked Insight: {} from {}",
            g.player(who).name,
            names.join(", "),
            g.player(q).name
        );
    }
    Ok(true)
}

// ======================================================== Birgi, God of Storytelling // Harnfel, Horn of Bounty
/// The back face of Birgi: Harnfel, Horn of Bounty, a {4}{R} legendary artifact ("Discard a card: Exile the top two
/// cards of your library. You may play those cards this turn."). The card data holds only a card's front face, so
/// Harnfel is an engine-made card (`cards::engine_made`): the spell on the stack and the permanent are Harnfel, and
/// the permanent's `phys` is Birgi's card, so that is what goes to the graveyard, hand or exile when it leaves.
/// Only a person casts it (the AI has no use for it that beats a 3-mana Birgi); its ability is the person's
/// (`human::gaps_c::harnfel`).
pub const HARNFEL: &str = "Harnfel, Horn of Bounty";

fn harnfel_opt(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || !crate::human::is_human(g, p) || !g.player(p).hand.contains(&c) {
        return Ok(vec![]);
    }
    let Some(h) = g.db.id(HARNFEL) else { return Ok(vec![]) };
    let cost = cost_of(g, p, h);
    if !can_pay_spell(g, p, c, &cost, false) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.0,
        label: "Harnfel, Horn of Bounty ({4}{R}): the back face, a legendary artifact".into(),
        act: Some(Action::Plan { f: harnfel_go, arg: c.0 as i64 }),
    }])
}

fn harnfel_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let Some(h) = g.db.id(HARNFEL) else { return Ok(false) };
    let (gn, pips) = cost_of(g, p, h).parts();
    // Harnfel, the back face, is the spell paid for
    if !g.player(p).hand.contains(&c) || !can_pay_price(g, p, h, gn, &pips, false) || !castable(g, p, h, "hand") {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    if !pay_price(g, p, h, gn, &pips, false)? {
        g.player_mut(p).hand.push(c); // unpaid: the card stays in hand
        return Ok(false);
    }
    g.player_mut(p).spells_this_turn += 1;
    crate::glog!(g, "  {} casts {HARNFEL} (the back face of Birgi)", g.player(p).name);
    // countered: the card (Birgi) goes where the counter sends it
    let spell = crate::engine::stack::cast_begin(g, p, h, "hand", Ctx::default(), 3.0, vec![])?.of(c);
    let Some((who, _)) = crate::engine::stack::cast_finish(g, p, spell)? else { return Ok(true) };
    let m = enter(g, who, h, Enter { was_cast: true, orig: (who != p).then_some(p), ..Enter::default() })?;
    g.perm_mut(m).phys = Some(c);
    Ok(true)
}

// ======================================================== Urabrask, Heretic Praetor
/// your upkeep: top card exiled, playable this turn; opponents: the next draw each upkeep is exiled instead and
/// playable that turn (so it is not a draw); unplayed cards stay exiled
fn urabrask(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = g.perm(src).owner;
    if p == o {
        if !g.player(p).library.is_empty()
            && trigger_window(g, p, Some(src), "exile the top card, playable this turn", None)?
            && let Some(c) = g.player_mut(p).library.pop()
        {
            let pl = g.player_mut(p);
            pl.hand.push(c);
            pl.impulse.push(c);
            pl.seen.insert(c);
            crate::glog!(g, "    Urabrask exiles {} (playable this turn)", g.db.get(c).name);
        }
    } else if g.player(p).alive
        && trigger_window(g, o, Some(src), &format!("{}'s next draw is exiled", g.player(p).name), None)?
    {
        g.player_mut(p).urabrask = Some(g.turn_stamp());
    }
    Ok(())
}

// ======================================================== Kefka, Court Mage // Kefka, Ruler of Ruin
/// mine._kefka_wheel: each player discards a card, then you draw a card for each card type among the discarded cards.
/// A person picks their discard.
pub fn kefka_wheel(g: &mut Game, p: PlayerId) -> Res {
    let mut discarded = vec![];
    let mut alive: Vec<PlayerId> = g.players.iter().filter(|q| q.alive).map(|q| q.id).collect();
    // CR 101.4: the players choose in APNAP order (the active player first, then in turn order)
    if let Some(start) = g.active.and_then(|a| alive.iter().position(|&q| q == a)) {
        alive.rotate_left(start);
    }
    for q in alive {
        if g.player(q).hand.is_empty() {
            continue;
        }
        let hand = g.player(q).hand.clone();
        let c = if human_of(g, q).is_some() {
            choices::pick_cards(g, q, &hand, 1, "Kefka: discard a card", "choose")?[0]
        } else {
            min_by(&hand, |x| card_worth(g, q, x, false)).unwrap() // their least useful card
        };
        discard_cards(g, q, &[c])?;
        discarded.push(c);
    }
    let mut bits = 0u8;
    for &c in &discarded {
        let t = g.db.get(c).types;
        for (i, k) in [
            Types::LAND,
            Types::CREATURE,
            Types::INSTANT,
            Types::SORCERY,
            Types::ARTIFACT,
            Types::ENCHANTMENT,
            Types::PLANESWALKER,
        ]
        .iter()
        .enumerate()
        {
            if t.has(*k) {
                bits |= 1 << i;
            }
        }
    }
    let n = bits.count_ones();
    if n > 0 {
        draw(g, p, n, false)?;
    }
    if g.log.is_some() {
        let names: Vec<&str> = discarded.iter().map(|&x| &*g.db.get(x).name).collect();
        let names = if names.is_empty() { "nothing".to_string() } else { names.join(", ") };
        crate::glog!(g, "    Kefka: {names} discarded, {} draws {n}", g.player(p).name);
    }
    Ok(())
}

/// enters or attacks: each player discards their least useful card, you draw one per card type discarded
fn kefka_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    let o = g.perm(src).owner;
    if m == src && trigger_window(g, o, Some(src), "each opponent discards", None)? {
        kefka_wheel(g, p)?;
    }
    Ok(())
}

fn kefka_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if atk.contains(&src)
        && !g.perm(src).data.truthy(DataKey::Ruin)
        && trigger_window(g, p, Some(src), "each opponent discards", None)?
    {
        kefka_wheel(g, p)?;
    }
    Ok(vec![])
}

/// {8} at sorcery speed: each opponent sacrifices their cheapest permanent (a token, else a land when they have lands
/// to spare), then it transforms: 5/7 flying
fn kefka_ruin(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner
        || post.is_none()
        || g.active != Some(p)
        || g.perm(src).data.truthy(DataKey::Ruin)
        || !can_pay(g, p, 8, "", false)
    {
        return Ok(vec![]);
    }
    let utility = 3.0 + 0.5 * g.opps(p).count() as f64; // the generic timing (the Kefka deck's own went 2026-11-01)
    Ok(vec![Opt {
        utility,
        label: "Kefka: {8}, transform".into(),
        act: Some(Action::Ability { src, f: kefka_ruin_go, arg: 0 }),
    }])
}

pub fn kefka_ruin_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    kefka_ruin_do(g, src, p)
}

/// Marvin, Murderous Mimic has Kefka's {8} ability while its controller has Kefka, Court Mage (not yet transformed):
/// Marvin pays and activates it. "Transform Kefka" names the object that has the ability (rule 201.5), which is Marvin,
/// and a permanent that is not a double-faced card can't transform (701.28c): Marvin does the sacrifices and nothing
/// transforms. Kefka's own plan (the transformation, 5/7 flier, the draws) is not served by it, so the AI weighs it as
/// the edict it is.
pub fn kefka_borrowed(g: &mut Game, src: PermId, p: PlayerId, post: Option<bool>, kefka: PermId) -> Vec<Opt> {
    let k = g.perm(kefka);
    if !k.on_bf || k.phased || k.data.truthy(DataKey::Ruin) || p != g.perm(src).owner {
        return vec![];
    }
    if post.is_none() || g.active != Some(p) || !can_pay(g, p, 8, "", false) {
        return vec![];
    }
    let utility = 1.0 + 0.5 * g.opps(p).count() as f64;
    vec![Opt {
        utility,
        label: "Kefka: {8}, each opponent sacrifices a permanent".into(),
        act: Some(Action::Ability { src, f: kefka_borrowed_go, arg: kefka.0 as i64 }),
    }]
}

fn kefka_borrowed_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let kefka = PermId(arg as u32);
    if g.perm(kefka).data.truthy(DataKey::Ruin) || !g.perm(kefka).on_bf {
        return Ok(false);
    }
    kefka_ruin_do(g, src, p)
}

/// pay {8} and activate the ability from `src`; `src` transforms if it is Kefka (Marvin, using the ability, is not a
/// double-faced card and stays as it is)
pub(crate) fn kefka_ruin_do(g: &mut Game, src: PermId, p: PlayerId) -> Res<bool> {
    if !g.perm(src).on_bf || g.perm(src).owner != p || !can_pay(g, p, 8, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 8, "", false)?.ok() {
        return Ok(false);
    }
    ability_run(g, p, Some(src), None, "{8}: each opponent sacrifices a permanent", Some(7.0), None, |g| {
        for q in g.opps(p).collect::<Vec<_>>() {
            if crate::human::is_human(g, q) {
                // their choice: any permanent, a land included
                let perms: Vec<PermId> = g.player(q).perms.iter().copied().filter(|&m| !g.perm(m).phased).collect();
                let lands = crate::impls::lands::present(g, q);
                let mut labels: Vec<String> = perms
                    .iter()
                    .map(|&m| crate::human::legal::describe_target(g, q, crate::human::Target::Perm(m)))
                    .collect();
                labels.extend(lands.iter().map(|&l| format!("{} (land)", g.db.get(g.perm(l).card()).name)));
                if labels.is_empty() {
                    continue;
                }
                let k = crate::human::choices::choose_one(
                    g,
                    q,
                    "choose",
                    "Kefka, Ruler of Ruin: sacrifice a permanent of your choice",
                    &labels,
                )?;
                if k < perms.len() {
                    die(g, perms[k], "sac")?;
                } else {
                    let l = lands[k - perms.len()];
                    crate::engine::turn::remove_land(g, q, l, Some(crate::engine::zones::Zone::Gy));
                }
                continue;
            }
            let toks: Vec<PermId> =
                g.player(q).perms.iter().copied().filter(|&m| g.perm(m).token && !g.perm(m).phased).collect();
            if !toks.is_empty() {
                let m = min_by(&toks, |m| pval(g, m)).unwrap(); // their choice: the cheapest thing
                die(g, m, "sac")?;
            } else if crate::impls::lands::present(g, q).len() > 4 {
                sac_last_land(g, q);
            } else if !g.player(q).perms.is_empty() {
                let perms = g.player(q).perms.clone();
                let m = min_by(&perms, |m| pval(g, m)).unwrap();
                die(g, m, "sac")?;
            } else if !crate::impls::lands::present(g, q).is_empty() {
                sac_last_land(g, q);
            }
        }
        let kefka = g.perm(src).cd.is_some_and(|c| &*g.db.get(c).name == "Kefka, Court Mage // Kefka, Ruler of Ruin");
        if kefka {
            let t = g.player(p).turns;
            g.player_mut(p).milestone.entry("kefka").or_insert(t);
            let x = g.perm_mut(src);
            x.data.set(DataKey::Ruin, Val::Bool(true));
            (x.pow, x.tgh, x.fly) = (5, 7, true);
        }
        crate::glog!(
            g,
            "  {} activates {} ({{8}}): each opponent sacrifices a permanent{}",
            g.player(p).name,
            if kefka { "Kefka" } else { "Kefka's ability (Marvin: nothing transforms)" },
            if kefka { "; Kefka transforms" } else { "" }
        );
        Ok(())
    })?;
    Ok(true)
}

/// q's last land to the graveyard (Python: `L = q.lands.pop(); q.gy.append(L.cd)`)
fn sac_last_land(g: &mut Game, q: PlayerId) {
    let l = *crate::impls::lands::present(g, q).last().unwrap();
    crate::engine::turn::remove_land(g, q, l, Some(crate::engine::zones::Zone::Gy));
}

/// Kefka, Ruler of Ruin: whenever an opponent loses life during your turn, you draw that many cards (not optional,
/// even if it decks you)
fn kefka_ruin_draw(g: &mut Game, src: Src, q: PlayerId, n: i32) -> Res {
    let p = g.perm(src).owner;
    if g.perm(src).data.truthy(DataKey::Ruin)
        && q != p
        && g.active == Some(p)
        && n > 0
        && g.player(p).alive
        && trigger_window(g, p, Some(src), &format!("draw {n}"), None)?
    {
        draw(g, p, n as u32, false)?;
    }
    Ok(())
}

// ======================================================== Old Fat Spider Can't See Me: chapter II
/// mine.damage_prevented: chapter II: all damage a creature would deal is prevented while the Saga remains
pub fn damage_prevented(g: &Game, m: PermId) -> bool {
    g.players.iter().any(|q| {
        q.perms
            .iter()
            .any(|&x| card_tag(g, x, Tag::Spider) && g.perm(x).data.get(DataKey::Prevent) == Some(&Val::Perm(m)))
    })
}

/// mine.spider_chapter2: the biggest opposing creature's damage is prevented while the Saga remains
pub fn spider_chapter2(g: &mut Game, p: PlayerId, saga: PermId) -> Res {
    let cr: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| g.is_creature(m) && !g.perm(m).phased && !untargetable(g, m))
        .collect();
    if let Some(t) = max_by(&cr, |m| epow(g, m) as f64) {
        g.perm_mut(saga).data.set(DataKey::Prevent, Val::Perm(t));
        crate::glog!(g, "    Old Fat Spider: all damage {} would deal is prevented", g.perm(t).name);
    }
    Ok(())
}

// ======================================================== Sauron: Underworld Breach + Brain Freeze / Grapeshot
// Storm: a copy per spell cast before it this turn (every player's). With Breach out, each one is recast from the
// graveyard for its mana cost plus three other graveyard cards; Brain Freeze on yourself supplies those cards.
const BRAIN_FREEZE: &str = "Brain Freeze";
const GRAPESHOT: &str = "Grapeshot";
/// mine.storm_count: spells cast this turn before the one resolving now
pub fn storm_count(g: &Game) -> i32 {
    (g.players.iter().map(|q| casts_this_turn(g, q.id)).ssum() - 1).max(0)
}

/// mine._opp_by: the living opponent (not life-locked) p's spell of these colours may target, with the lowest key
fn opp_by(g: &Game, p: PlayerId, colours: crate::cards::Colors, key: impl Fn(PlayerId) -> f64) -> Option<PlayerId> {
    let mut opps = crate::engine::values::target_opponents(g, p, colours);
    opps.retain(|&q| !g.player(q).life_locked);
    min_by(&opps, key)
}

/// storm (spells cast before it this turn, by anyone); each copy mills a player 3. Held for the Underworld Breach
/// line, where it mills you for fuel, then the table. The line passes its targets in ctx.mill (one per copy).
fn brain_freeze(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let n = ctx.storm.unwrap_or_else(|| storm_count(g)) + 1;
    let blue = crate::cards::Colors::from_letters("U");
    for i in 0..n.max(0) as usize {
        let q = match ctx.mill.get(i) {
            Some(&q) => Some(q),
            None => opp_by(g, p, blue, |x| g.player(x).library.len() as f64),
        };
        // a copy whose target can't be targeted does nothing
        if let Some(q) = q
            && crate::engine::values::may_target_player(g, p, q, blue)
        {
            mill(g, q, 3)?;
        }
    }
    crate::glog!(g, "    Brain Freeze: {n} cop{}, 3 cards each", if n == 1 { "y" } else { "ies" });
    Ok("gy")
}

/// storm; each copy deals 1 damage to any target (lowest-life opponent first, so the copies kill someone). Held for
/// the Breach line
fn grapeshot(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let n = ctx.storm.unwrap_or_else(|| storm_count(g)) + 1;
    let mut left = n;
    while left > 0 {
        let red = crate::cards::Colors::from_letters("R");
        let Some(q) = opp_by(g, p, red, |x| g.player(x).life as f64) else { break };
        let k = left.min(g.player(q).life.max(1));
        lose_life(g, q, k, Some(p), "burn", None)?;
        left -= k;
        check_state(g)?;
    }
    crate::glog!(g, "    Grapeshot: {n} damage");
    Ok("gy")
}

// ======================================================== ais.py: Breach escapes, Panoptic Mirror, LED, Citadel
const SPECIALX: [Tag; 6] = [Tag::Rean, Tag::Fill, Tag::Yawg, Tag::Avarice, Tag::Mastery, Tag::Crackle];

/// the best legal target of a removal card (its `rem` tag), if any
fn best_target(g: &Game, p: PlayerId, c: CardId) -> Option<PermId> {
    let t = &g.db.get(c).tags;
    let rk = t.str(Tag::Rem)?;
    let tg = legal_targets(g, p, rk, t.str(Tag::Tgt).unwrap_or("c"), t.has(Tag::Mv4), Some(c));
    max_by(&tg, |m| pval(g, m))
}

/// ais.breach_escape: cast c from the graveyard with Underworld Breach (its mana cost, exile three others)
fn breach_escape(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let pl = g.player(p);
    if !pl.gy.contains(&c) || pl.gy.len() < 4 || !has(g, p, Tag::Breach) {
        return Ok(false);
    }
    if g.cast_checks() && !castable(g, p, c, "gy") {
        return Ok(false); // Drannith Magistrate, Rule of Law ...
    }
    let (cg, cp) = cost_of(g, p, c).parts();
    if !can_pay_price(g, p, c, cg, &cp, false) {
        return Ok(false);
    }
    if !pay_price(g, p, c, cg, &cp, false)? {
        return Ok(false);
    }
    let mut others: Vec<(f64, CardId)> = g
        .player(p)
        .gy
        .iter()
        .copied()
        .filter(|&x| x != c)
        .map(|x| (card_worth(g, p, x, true) + 0.01 * card_worth(g, p, x, false), x))
        .collect();
    others.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let pl = g.player_mut(p);
    for &(_, x) in others.iter().take(3) {
        remove_card(&mut pl.gy, x);
        pl.exile.push(x);
    }
    let kefka = g.player(p).key == "kefka";
    if kefka {
        crate::impls::kefka::gy_left(g, p, 3)?; // Garrison Excavator: the three exiled to the escape cost
    }
    let mut ctx = Ctx::default();
    if g.db.get(c).tag(Tag::Rem)
        && let Some(t) = best_target(g, p, c)
    {
        ctx.target = Some(t);
    }
    crate::glog!(g, "  {} escapes {} with Underworld Breach", g.player(p).name, g.db.get(c).name);
    g.player_mut(p).stat("breach_escapes", 1);
    cast_card(g, p, c, "escape", ctx)?;
    if kefka {
        crate::impls::kefka::gy_left(g, p, 1)?; // and the escaped card itself leaving the graveyard
    }
    Ok(true)
}

/// ais.mirror_candidates: instants/sorceries in hand worth imprinting on Panoptic Mirror (copied free every upkeep)
pub fn mirror_candidates(g: &Game, p: PlayerId) -> Vec<(f64, CardId)> {
    let mut out = vec![];
    for &c in &g.player(p).hand {
        let d = g.db.get(c);
        let t = &d.tags;
        if !(d.instant || d.sorcery) || t.has(Tag::Ctr) || t.has(Tag::X) || t.has(Tag::Tokx) {
            continue;
        }
        if SPECIALX.iter().any(|&k| t.has(k)) || t.has(Tag::Fbgrant) {
            continue;
        }
        let mut v = card_worth(g, p, c, false);
        if t.has(Tag::Rem) {
            v = v.max(40.0);
        }
        if t.has(Tag::Wipe) {
            v = v.max(30.0);
        }
        if v >= 25.0 {
            out.push((v, c));
        }
    }
    out
}

/// ais.mirror_imprint_options
fn mirror_imprint_options(g: &mut Game, p: PlayerId) -> Vec<Opt> {
    let mut out = vec![];
    for m in find(g, p, Tag::Panoptic) {
        let name = g.perm(m).name;
        if g.perm(m).tapped || blocked(g, p, name) {
            continue;
        }
        for (v, c) in mirror_candidates(g, p) {
            if !crate::engine::mana::can_pay_tapping(g, p, &[m], g.db.get(c).cmc, "") {
                continue;
            }
            out.push(Opt {
                utility: 1.5 + v / 12.0,
                label: format!("Panoptic Mirror imprints {}", g.db.get(c).name),
                act: Some(Action::Plan { f: mirror_imprint, arg: ((c.0 as i64) << 32) | m.0 as i64 }),
            });
        }
    }
    out
}

fn mirror_imprint(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (m, c) = (PermId(arg as u32), CardId((arg >> 32) as u16));
    let cmc = g.db.get(c).cmc;
    if g.perm(m).tapped
        || !g.perm(m).on_bf
        || g.perm(m).owner != p
        || !g.player(p).hand.contains(&c)
        || !can_pay(g, p, cmc, "", false)
    {
        return Ok(false);
    }
    if !pay(g, p, cmc, "", false)?.ok() {
        return Ok(false);
    }
    g.perm_mut(m).tapped = true;
    let pl = g.player_mut(p);
    remove_card(&mut pl.hand, c);
    pl.exile.push(c);
    g.imprint.push((m, c));
    crate::glog!(g, "  {} imprints {} on Panoptic Mirror", g.player(p).name, g.db.get(c).name);
    g.player_mut(p).stat("mirror_imprints", 1);
    Ok(true)
}

/// ais.mirror_upkeep: at the beginning of your upkeep, you may copy a card exiled with Panoptic Mirror and cast the
/// copy free
pub fn mirror_upkeep(g: &mut Game, p: PlayerId) -> Res {
    // the copy is cast as the trigger resolves: not past an opponent's Teferi, Time Raveler
    if !crate::impls::line_check::instant_speed_ok(g, p) {
        return Ok(());
    }
    for m in find(g, p, Tag::Panoptic) {
        let cs: Vec<CardId> =
            g.imprint.iter().filter(|x| x.0 == m && g.player(p).exile.contains(&x.1)).map(|x| x.1).collect();
        if cs.is_empty() || g.perm(m).phased || g.perm(m).neutered {
            continue;
        }
        if crate::human::is_human(g, p) {
            // "you may copy a card exiled with it and cast the copy": the person's card, modes and targets
            let labels: Vec<String> = cs.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
            let prompt = "Panoptic Mirror: cast a copy of which card?";
            if let Some(k) = crate::human::choices::choose(g, p, "choose", prompt, &labels, Some("none"), None)? {
                g.player_mut(p).stat("mirror_copies", 1);
                crate::engine::cast::copy_spell(g, p, cs[k], None, true)?;
                if g.over {
                    return Ok(());
                }
            }
            continue;
        }
        let (mut best, mut bv, mut bctx) = (None, 0.0, Ctx::default());
        for c in cs {
            let mut ctx = Ctx::default();
            let mut v = card_worth(g, p, c, false);
            let t = g.db.get(c).tags.clone();
            if t.has(Tag::Rem) {
                let Some(tg) = best_target(g, p, c) else { continue };
                ctx.target = Some(tg);
                v = 10.0 * pval(g, tg);
                if pval(g, tg) < 2.0 {
                    continue;
                }
            }
            if let Some(kind) = t.str(Tag::Wipe) {
                let (ol, ml, victim) = wipe_eval(g, p, kind);
                if ol - 1.2 * ml < 6.0 {
                    continue;
                }
                v = 10.0 * (ol - 1.2 * ml);
                ctx.victim = victim;
            }
            if v > bv {
                (best, bv, bctx) = (Some(c), v, ctx);
            }
        }
        if let Some(c) = best {
            g.player_mut(p).stat("mirror_copies", 1);
            cast_spell_copy(g, p, c, Some(&bctx))?;
            if g.over {
                return Ok(());
            }
        }
    }
    Ok(())
}

/// ais.led_options: Lion's Eye Diamond: discard your hand, sacrifice: three mana of one colour. Only worth it with an
/// empty hand and something to spend the mana on (commander, flashback, escape).
fn led_options(g: &mut Game, p: PlayerId) -> Vec<Opt> {
    let mut leds = vec![];
    for m in find(g, p, Tag::Led) {
        let name = g.perm(m).name;
        if !blocked(g, p, name) {
            leds.push(m);
        }
    }
    if leds.is_empty() {
        return vec![];
    }
    // --- t6-ai-b: a wheel in hand: the crack pays for it (the wheel is on the stack, the hand it discards goes anyway)
    let mut out = led_wheel_options(g, p);
    if g.player(p).hand.iter().any(|&c| !g.db.get(c).land) {
        return out;
    }
    let Some((best, blue)) = led_uses(g, p, None) else { return out };
    out.push(Opt {
        utility: best - 1.0,
        label: "Lion's Eye Diamond".into(),
        act: Some(Action::Plan { f: led_go, arg: ((blue as i64) << 32) | leds[0].0 as i64 }),
    });
    out
}

/// --- doomsday-led: Lion's Eye Diamond is on the table and usable (not shut off by a Disruptor Flute)
pub fn led_on_table(g: &Game, p: PlayerId) -> bool {
    find(g, p, Tag::Led).iter().any(|&m| !crate::engine::values::stopped(g, g.perm(m).name))
}

/// --- doomsday-led: crack Lion's Eye Diamond for a spell that is being cast (a mana ability: the spell is on the stack,
/// so it is not discarded): discard the hand except `keep`, sacrifice the diamond, add three mana of `kind`.
/// False (nothing done) when there is no usable diamond
pub fn crack_led(g: &mut Game, p: PlayerId, keep: &[CardId], kind: Kind) -> Res<bool> {
    let Some(m) = find(g, p, Tag::Led).first().copied() else { return Ok(false) };
    let name = g.perm(m).name;
    if blocked(g, p, name) {
        return Ok(false);
    }
    let rest: Vec<CardId> = g.player(p).hand.iter().copied().filter(|c| !keep.contains(c)).collect();
    discard_cards(g, p, &rest)?;
    leave(g, m)?;
    let cd = g.perm(m).cd.unwrap();
    let pl = g.player_mut(p);
    pl.gy.push(cd);
    pl.mana.add(kind, 3);
    g.player_mut(p).stat("led_used", 1);
    Ok(true)
}

/// a use for a crack with a hand of lands only: (the best use's value, whether the mana is blue) or None. `ignore`:
/// a card of the hand that is not there when the diamond is on the table (the diamond itself, for the statistics)
fn led_uses(g: &Game, p: PlayerId, ignore: Option<CardId>) -> Option<(f64, bool)> {
    let pl = g.player(p);
    // --- doomsday-led: a Doomsday in hand the diamond pays for (its {B}{B}{B}, or mana the pile needs) is a use, whatever
    // else the hand holds: the crack happens inside the Doomsday cast (`doomsday::go_doomsday`), not as a play of its own
    if crate::impls::doomsday::led_use(g, p) {
        return Some((16.0, false));
    }
    if pl.hand.iter().any(|&c| Some(c) != ignore && !g.db.get(c).land) {
        return None;
    }
    let tot = total_mana(g, p, false);
    let avail = tot + 3;
    let mut uses: Vec<f64> = vec![];
    if pl.cmd_in_zone {
        let cost = cost_of(g, p, pl.cmd);
        let need = cost.total();
        if need > tot && need <= avail {
            uses.push(8.0);
        }
    }
    for &c in &pl.gy {
        if g.db.get(c).tags.str(Tag::Fb).is_some() {
            // the flashback price with every tax and reduction (`gycast::flashback_price`)
            let Some(fb) = crate::engine::gycast::flashback_price(g, p, c) else { continue };
            let need = fb.total();
            if need > tot && need <= avail {
                uses.push(3.0);
            }
        }
    }
    if has(g, p, Tag::Breach) && pl.gy.len() >= 4 {
        uses.push(4.0);
    }
    if uses.is_empty() {
        return None;
    }
    let blue = pl.cmd_in_zone && g.db.get(pl.cmd).colors.has('U') && tot < 3;
    Some((uses.iter().copied().fold(f64::NEG_INFINITY, f64::max), blue))
}

/// --- t6-ai-b: the wheels Lion's Eye Diamond fuels: it makes the {2}{colour} they cost
const LED_WHEELS: [&str; 3] = ["Wheel of Fortune", "Windfall", "Timetwister"];

/// the colour of a wheel's single pip and what its cost still needs from other sources once three mana of that colour
/// are made (`None`: the diamond cannot pay for it, or the other mana can't make up the rest)
fn led_wheel_plan(g: &Game, p: PlayerId, w: CardId) -> Option<char> {
    if !LED_WHEELS.contains(&&*g.db.get(w).name) || !castable(g, p, w, "hand") {
        return None;
    }
    // the deck must want the wheel itself (its priority: a small or stuck hand, no combo piece to wheel away)
    if crate::ai::decks::deck_prio_f(g, p, w) <= 0.0 {
        return None;
    }
    // Windfall draws as many cards as the most any player discarded *to it*: the cards the diamond discards first do not
    // count, so the crack costs draws unless an opponent's hand is at least as big as the rest of ours
    if &*g.db.get(w).name == "Windfall" {
        let rest = g.player(p).hand.iter().filter(|&&x| x != w && &*g.db.get(x).name != "Lion's Eye Diamond").count();
        if rest > g.opps(p).map(|q| g.player(q).hand.len()).max().unwrap_or(0) {
            return None;
        }
    }
    let cost = cost_of(g, p, w);
    let colour = cost.pips().chars().next()?;
    if cost.pips().chars().any(|c| c != colour) || cost.pips().chars().count() > 3 {
        return None;
    }
    let rest = (cost.total()).saturating_sub(3);
    (rest == 0 || can_pay_spell(g, p, w, &cost.left(rest, String::new()), false)).then_some(colour)
}

/// --- t6-ai-b: Lion's Eye Diamond on the table, a wheel in hand the deck wants to cast now (`card_utility`): crack the
/// diamond as the wheel is cast. Real play puts the wheel on the stack, then pays {2}{R} / {2}{U} with the diamond's
/// mana (discarding the rest of the hand, which the wheel would discard anyway); the three mana pay the wheel from
/// nothing, or leave the lands for the seven new cards. Offered a little above the plain cast of the wheel; never
/// when the deck would not cast the wheel (no empty plan: the hand would only be thrown away)
fn led_wheel_options(g: &Game, p: PlayerId) -> Vec<Opt> {
    let s = Situation::new(g, p);
    let mut out = vec![];
    for &w in &g.player(p).hand {
        let Some(colour) = led_wheel_plan(g, p, w) else { continue };
        let Some(u) = card_utility(g, p, &s, w) else { continue };
        let arg = ((colour == 'U') as i64) << 32 | w.0 as i64;
        out.push(Opt {
            utility: u + 0.25,
            label: format!("{} (Lion's Eye Diamond)", g.db.get(w).name),
            act: Some(Action::Plan { f: led_wheel_go, arg }),
        });
    }
    out
}

fn led_wheel_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let w = CardId(arg as u16);
    let leds = find(g, p, Tag::Led);
    let Some(&m) = leds.first() else { return Ok(false) };
    if !g.player(p).hand.contains(&w) || led_wheel_plan(g, p, w).is_none() {
        return Ok(false);
    }
    let rest: Vec<CardId> = g.player(p).hand.iter().copied().filter(|&c| c != w).collect();
    discard_cards(g, p, &rest)?;
    leave(g, m)?;
    let cd = g.perm(m).cd.unwrap();
    let pl = g.player_mut(p);
    pl.gy.push(cd);
    let blue = (arg >> 32) != 0;
    pl.mana.add(if blue { Kind::U } else { Kind::R }, 3);
    crate::glog!(
        g,
        "  {} cracks Lion's Eye Diamond for {} to cast {}",
        g.player(p).name,
        if blue { "UUU" } else { "RRR" },
        g.db.get(w).name
    );
    g.player_mut(p).stat("led_used", 1);
    g.player_mut(p).stat("led_wheel", 1);
    crate::ai::brain::do_cast(g, p, w, None)?;
    Ok(true)
}

/// --- t6-ai-b (stats): would a crack of the diamond c, cast now, have a use? A wheel in hand it could pay for, or a
/// hand of lands only with a use for the mana (`led_uses`); the diamond alone in a hand with other cards has none
pub fn led_use_open(g: &Game, p: PlayerId, led: CardId) -> bool {
    g.player(p).hand.iter().any(|&w| w != led && led_wheel_plan(g, p, w).is_some())
        || led_uses(g, p, Some(led)).is_some()
}

fn led_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (m, blue) = (PermId(arg as u32), (arg >> 32) != 0);
    if !g.perm(m).on_bf || g.perm(m).owner != p || g.player(p).hand.iter().any(|&c| !g.db.get(c).land) {
        return Ok(false);
    }
    let hand = g.player(p).hand.clone();
    discard_cards(g, p, &hand)?;
    leave(g, m)?;
    let cd = g.perm(m).cd.unwrap();
    let pl = g.player_mut(p);
    pl.gy.push(cd);
    if blue {
        pl.mana.add(Kind::U, 3);
    } else {
        pl.mana.add(Kind::R, 3);
    }
    crate::glog!(g, "  {} cracks Lion's Eye Diamond for {}", g.player(p).name, if blue { "UUU" } else { "RRR" });
    g.player_mut(p).stat("led_used", 1);
    Ok(true)
}

/// ais.citadel_options: Bolas's Citadel: play lands and cast spells from the top of your library, paying life equal
/// to mana value; {T}, sacrifice ten nonland permanents: each opponent loses 10 life
fn citadel_options(g: &mut Game, p: PlayerId) -> Vec<Opt> {
    let mut out = vec![];
    let cits: Vec<PermId> = find(g, p, Tag::Citadel).into_iter().filter(|&m| !g.perm(m).phased).collect();
    if cits.is_empty() || g.player(p).library.is_empty() {
        return out;
    }
    let top = *g.player(p).library.last().unwrap();
    let d = g.db.get(top);
    let t = &d.tags;
    let floor = crate::ai::plans::citadel_floor(g, p);
    if d.land {
        if g.player(p).land_turn != g.player(p).turns as i32 {
            out.push(Opt {
                utility: 3.0,
                label: format!("Citadel: play {}", d.name),
                act: Some(Action::Plan { f: citadel_land, arg: top.0 as i64 }),
            });
        }
    } else if (g.cast_checks() && !castable(g, p, top, "lib")) || crate::engine::cast::ai_wastes_free_cast(g, p, top) {
        // Drannith Magistrate, Rule of Law ...; life is no mana, so Vexing Bauble and the like would counter it
    } else if g.player(p).life - d.face_mv as i32 >= floor
        && !t.has(Tag::Ctr)
        && !t.has(Tag::X)
        && !t.has(Tag::Tokx)
        && !(SPECIALX.iter().any(|&k| t.has(k)) && !d.has_dsl())
    {
        let mut u = card_utility(g, p, &Situation::new(g, p), top);
        if t.has(Tag::Rem) {
            u = best_target(g, p, top).map(|m| pval(g, m) - 3.0);
        }
        if let Some(u) = u {
            out.push(Opt {
                utility: u + 0.6,
                label: format!("Citadel: cast {}", d.name),
                act: Some(Action::Plan { f: citadel_cast, arg: top.0 as i64 }),
            });
        }
    }
    let fodder = g.player(p).perms.iter().filter(|&&m| !g.perm(m).phased).count();
    let cit = cits[0];
    if !g.perm(cit).tapped && fodder >= 10 {
        let name = g.perm(cit).name;
        if !blocked(g, p, name) {
            let kills = g.opps(p).filter(|&q| crate::engine::life::would_die(g, q, 10)).count();
            out.push(Opt {
                utility: 6.0 * kills as f64 + if kills > 0 { 1.0 } else { -2.0 },
                label: "Citadel: sacrifice ten".into(),
                act: Some(Action::Plan { f: citadel_boom, arg: cit.0 as i64 }),
            });
        }
    }
    out
}

fn citadel_land(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let top = CardId(arg as u16);
    if g.player(p).library.last() != Some(&top) {
        return Ok(false);
    }
    g.player_mut(p).library.pop();
    crate::engine::turn::play_land_card(g, p, top, "plays from the top (Citadel):")?;
    Ok(true)
}

fn citadel_cast(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let top = CardId(arg as u16);
    let cmc = g.db.get(top).face_mv as i32;
    if g.player(p).library.last() != Some(&top) || g.player(p).life - cmc < crate::ai::plans::citadel_floor(g, p) {
        return Ok(false);
    }
    let mut ctx = Ctx::default();
    let t = g.db.get(top).tags.clone();
    if t.has(Tag::Rem) {
        let Some(m) = best_target(g, p, top) else { return Ok(false) };
        ctx.target = Some(m);
    }
    if let Some(kind) = t.str(Tag::Wipe) {
        ctx.victim = wipe_eval(g, p, kind).2;
    }
    let cast = crate::engine::cast::cast_held(g, p, top, "lib", "lib", ctx, |h| {
        // (life is paid in place of the mana cost; a cost increase is still paid, CR 601.2f)
        if !crate::engine::cast::pay_free(h, p, top, "lib")?.ok() {
            return Ok(false);
        }
        h.player_mut(p).library.pop();
        lose_life(h, p, cmc, Some(p), "other", None)?;
        h.player_mut(p).stat("citadel_casts", 1);
        crate::glog!(h, "  {} casts {} from the top for {cmc} life (Citadel)", h.player(p).name, h.db.get(top).name);
        Ok(true)
    })?;
    Ok(cast.was_cast())
}

fn citadel_boom(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let cit = PermId(arg as u32);
    let mut fod: Vec<(f64, PermId)> =
        g.player(p).perms.iter().copied().filter(|&m| !g.perm(m).phased).map(|m| (pval(g, m), m)).collect();
    fod.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    fod.truncate(10);
    if fod.len() < 10 || !g.perm(cit).on_bf || g.perm(cit).owner != p {
        return Ok(false);
    }
    g.perm_mut(cit).tapped = true;
    for (_, m) in fod {
        die(g, m, "sac")?;
    }
    for q in g.opps(p).collect::<Vec<_>>() {
        lose_life(g, q, 10, Some(p), "other", None)?;
    }
    crate::glog!(g, "  {} sacrifices ten permanents to Bolas's Citadel", g.player(p).name);
    check_state(g)?;
    Ok(true)
}

/// ais.breach_gc_options: Breach escapes, Mirror imprints and LED as AI options (and Bolas's Citadel)
pub fn breach_gc_options(g: &mut Game, p: PlayerId) -> Res<Vec<Opt>> {
    let mut out = vec![];
    if has(g, p, Tag::Breach) {
        for (v, c) in breach_candidates(g, p, true) {
            out.push(Opt {
                utility: v / 10.0 - 0.5,
                label: format!("escape {}", g.db.get(c).name),
                act: Some(Action::Plan { f: breach_escape, arg: c.0 as i64 }),
            });
        }
    }
    out.extend(mirror_imprint_options(g, p));
    out.extend(led_options(g, p));
    out.extend(citadel_options(g, p));
    Ok(out)
}

// ======================================================== Sephiroth
// ------------------------------------------------------------------ Displacer Kitten
/// mine.ETB_VALUE: what entering again is worth, by the card's tags (in Python's dict order)
pub(crate) const ETB_VALUE: [(Tag, f64); 9] = [
    (Tag::Atraxa, 8.0),
    (Tag::Archon, 6.0),
    (Tag::Rsd, 4.0),
    (Tag::Titan, 3.0),
    (Tag::Witness, 2.5),
    (Tag::Wall, 2.0),
    (Tag::Wurm, 4.0),
    (Tag::Bowmasters, 2.5),
    (Tag::Skate, 3.0),
];

/// a permanent of p's on the battlefield (Python's `m in p.perms`)
fn on_bf_of(g: &Game, p: PlayerId, m: PermId) -> bool {
    g.perm(m).on_bf && g.perm(m).owner == p
}

/// the tokens a card makes when it enters (the `tok=N` tag): worth more flying or with deathtouch (Hornet Queen = 4.0)
fn token_etb_value(t: &crate::cards::Tags) -> f64 {
    let n = t.int_or_0(Tag::Tok) as f64;
    if n <= 0.0 {
        return 0.0;
    }
    n * (0.6 + if t.has(Tag::Tokfly) { 0.2 } else { 0.0 } + if t.has(Tag::Tokdt) { 0.2 } else { 0.0 })
}

/// mine.etb_value: what re-entering the battlefield is worth for permanent m (its enters-the-battlefield effects)
pub fn etb_value(g: &Game, p: PlayerId, m: PermId) -> f64 {
    let cv = crate::impls::cloud::reenter_value(g, p, m);
    if cv > 0.0 {
        return cv; // Cloud, Midgar Mercenary: his search again
    }
    let x = g.perm(m);
    let Some(cd) = x.cd else { return 0.0 };
    let d = g.db.get(cd);
    let t = &d.tags;
    let mut v = ETB_VALUE.iter().filter(|(k, _)| t.has(*k)).map(|x| x.1).psum();
    if g.player(p).key == "seph" {
        v += token_etb_value(t); // Hornet Queen's four Insects, every time
    }
    if t.has(Tag::Draw) && d.perm {
        v += 1.5 * t.int_or_0(Tag::Draw) as f64;
    }
    if &*d.name == "Priest of Gix" {
        v = v.max(3.5); // three mana back each time it enters (its dsl trigger is not a tag)
    }
    if g.registry.get(cd).is_some_and(|i| i.etb.is_some()) {
        v = v.max(2.0);
    }
    if t.has(Tag::Bahamut) {
        v = bahamut_restart(g, p, m); // Summon: Bahamut starts over at chapter I
    }
    if let (Some(start), Some(l)) = (d.start_loyalty, x.loyalty) {
        v = v.max(0.6 * (start - l) as f64);
    }
    v -= 0.5 * x.plus.max(0) as f64; // counters are lost
    if !g.auras.is_empty() && g.is_creature(m) {
        v -= 2.0 * crate::impls::common::auras_on(g, m).len() as f64;
    }
    v
}

/// each noncreature spell you cast flickers your permanent with the best enters-the-battlefield value (Atraxa, Grand
/// Unifier, Eternal Witness ...); stolen permanents are left alone. A person picks (up to one).
fn kitten(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let p = g.perm(src).owner;
    let d = g.db.get(c);
    if caster != p || d.creature || d.land || !on_bf_of(g, p, src) || g.perm(src).phased {
        return Ok(());
    }
    let cands = |g: &Game| -> Vec<PermId> {
        g.player(p)
            .perms
            .iter()
            .copied()
            .filter(|&m| {
                let x = g.perm(m);
                m != src && !x.token && !x.phased && x.cd.is_some() && x.orig == p
            })
            .collect()
    };
    let cs = cands(g);
    if cs.is_empty() {
        return Ok(());
    }
    let hum = human_of(g, p).is_some();
    let best = first_max(&cs, |m| etb_value(g, p, m)).unwrap();
    if !hum && etb_value(g, p, best) < 2.0 {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "flicker a permanent", None)? {
        return Ok(());
    }
    let cs: Vec<PermId> = cs.into_iter().filter(|&m| on_bf_of(g, p, m)).collect();
    if hum {
        // practice mode: up to one, your pick
        if cs.is_empty() {
            return Ok(());
        }
        let Some(m) = cards::pick_perm(
            g,
            p,
            "target",
            "Displacer Kitten: flicker one of your nonland permanents?",
            &cs,
            Some("none"),
        )?
        else {
            return Ok(());
        };
        let (cd, was_cmd) = (g.perm(m).cd.unwrap(), g.perm(m).is_cmd);
        crate::glog!(g, "    Displacer Kitten flickers {}", g.perm(m).name);
        leave(g, m)?;
        let n = enter(g, p, cd, Enter { orig: Some(p), ..Enter::default() })?;
        g.perm_mut(n).is_cmd = was_cmd;
        return exiled_from_bf(g, m, Some(n));
    }
    let Some(m) = first_max(&cs, |m| etb_value(g, p, m)) else { return Ok(()) };
    if etb_value(g, p, m) < 2.0 {
        return Ok(());
    }
    let (cd, was_cmd) = (g.perm(m).cd.unwrap(), g.perm(m).is_cmd);
    crate::glog!(g, "    Displacer Kitten flickers {}", g.perm(m).name);
    leave(g, m)?;
    let n = enter(g, p, cd, Enter { orig: Some(p), ..Enter::default() })?;
    g.perm_mut(n).is_cmd = was_cmd;
    exiled_from_bf(g, m, Some(n))?; // (Soulherder)
    Ok(())
}

// ------------------------------------------------------------------ Nim Deathmantle
/// Marchesa's returns due at the next end step include card cd (Python's `g.marchesa_due`, set by marchesa.py's card
/// code, impls/marchesa.rs)
fn marchesa_returns(g: &Game, cd: CardId) -> bool {
    g.marchesa_due.iter().any(|&(_, c, _)| c == cd)
}

/// whenever a nontoken creature is put into your graveyard from the battlefield, you may pay {4}: return it and
/// attach this Equipment to it (when it's worth it; a person decides to pay).
fn nim_return(g: &mut Game, src: Src, m: PermId) -> Res {
    let p = g.perm(src).owner;
    let x = g.perm(m);
    let Some(cd) = x.cd else { return Ok(()) };
    if !on_bf_of(g, p, src) || g.perm(src).phased || x.token || x.orig != p || !g.player(p).gy.contains(&cd) {
        return Ok(());
    }
    if g.player(p).is_commander(cd) {
        return Ok(());
    }
    let hum = human_of(g, p).is_some();
    if !hum
        && (!can_pay(g, p, 4, "", false) || (pval(g, m) < 3.0 && etb_value(g, p, m) < 2.5) || marchesa_returns(g, cd))
    {
        return Ok(());
    }
    let name = g.perm(m).name;
    if !trigger_window(g, p, Some(src), &format!("pay {{4}}: return {name}"), None)? {
        return Ok(());
    }
    if hum {
        // practice mode: you may pay {4}
        if !choices::pay_tax(g, p, 4, &format!("Nim Deathmantle: return {name} and attach it"))? {
            return Ok(());
        }
        if !g.player(p).gy.contains(&cd) {
            return Ok(());
        }
        remove_card(&mut g.player_mut(p).gy, cd);
        let n = enter(g, p, cd, Enter { orig: Some(p), ..Enter::default() })?;
        g.perm_mut(src).attached = Some(n);
        crate::glog!(g, "    {} pays 4: Nim Deathmantle returns {}", g.player(p).name, g.perm(n).name);
        return Ok(());
    }
    if g.player(p).is_commander(cd) || !can_pay(g, p, 4, "", false) {
        return Ok(());
    }
    if marchesa_returns(g, cd) {
        return Ok(()); // Marchesa returns it free
    }
    if pval(g, m) < 3.0 && etb_value(g, p, m) < 2.5 {
        return Ok(());
    }
    if !pay(g, p, 4, "", false)?.ok() {
        return Ok(());
    }
    if !g.player(p).gy.contains(&cd) {
        // left the graveyard while paying (a Treasure's sacrifice set off a sweep): no return
        crate::glog!(g, "    {} pays 4, but {name} has left the graveyard", g.player(p).name);
        return Ok(());
    }
    remove_card(&mut g.player_mut(p).gy, cd);
    let n = enter(g, p, cd, Enter { orig: Some(p), ..Enter::default() })?;
    g.perm_mut(src).attached = Some(n);
    crate::glog!(g, "    {} pays 4: Nim Deathmantle returns {}", g.player(p).name, g.perm(n).name);
    Ok(())
}

/// equip {4}: onto your best creature (a bomb first)
fn nim_equip(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner || post.is_none() || !can_pay(g, p, 4, "", false) {
        return Ok(vec![]);
    }
    if let Some(a) = g.perm(src).attached
        && on_bf_of(g, p, a)
        && !g.perm(a).phased
    {
        return Ok(vec![]);
    }
    let mikaeus = has(g, p, Tag::Mikaeus);
    let cre: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m)
                && !x.phased
                && x.cd.is_some()
                && !(card_name(g, m) == Some("Triskelion") && mikaeus) // +2/+2 would stop its loop needing no outlet
                && crate::engine::stack::may_equip(g, p, src, m)
        })
        .collect();
    let Some(t) = first_max(&cre, |m| pval(g, m) + crate::impls::tymna_cards::equip_holder_value(g, p, src, m)) else {
        return Ok(vec![]);
    };
    Ok(vec![Opt {
        utility: 1.0 + 0.2 * pval(g, t),
        label: "equip Nim Deathmantle".into(),
        act: Some(Action::Ability { src, f: nim_equip_go, arg: t.0 as i64 }),
    }])
}

fn nim_equip_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let t = PermId(arg as u32);
    if !can_pay(g, p, 4, "", false) || !on_bf_of(g, p, t) {
        return Ok(false);
    }
    crate::glog!(g, "  {} equips Nim Deathmantle to {}", g.player(p).name, g.perm(t).name);
    equip_to(g, p, src, t, 4)
}

// ------------------------------------------------------------------ Triskelion
/// enters with three +1/+1 counters
fn trisk_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        repl::put_plus(g, src, 3);
    }
    Ok(())
}

/// remove a +1/+1 counter: 1 damage to any target (lethal players, X/1 creatures, or its own last counters when Nim
/// Deathmantle can bring it back)
fn trisk_ping(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let plus = g.perm(src).plus;
    if p != g.perm(src).owner || plus <= 0 || post.is_none() {
        return Ok(vec![]);
    }
    let opps: Vec<PlayerId> = g.opps(p).collect();
    let lethal = crate::engine::choice::target_opps(g, p)
        .into_iter()
        .find(|&q| crate::engine::life::damage_kills(g, Some(p), None, q, plus));
    let tg = opps
        .iter()
        .flat_map(|&q| g.player(q).perms.iter().copied())
        .find(|&m| g.is_creature(m) && etgh(g, m) <= 1 && pval(g, m) >= 2.5 && !untargetable(g, m));
    if lethal.is_none() && tg.is_none() {
        return Ok(vec![]);
    }
    let arg = (lethal.map_or(0, |q| q.0 as i64 + 1) << 40) | tg.map_or(0, |m| m.0 as i64 + 1);
    Ok(vec![Opt {
        utility: if lethal.is_some() { 8.0 } else { 2.0 },
        label: "Triskelion ping".into(),
        act: Some(Action::Ability { src, f: trisk_ping_go, arg }),
    }])
}

fn trisk_ping_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let lethal = match arg >> 40 {
        0 => None,
        q => Some(PlayerId((q - 1) as u8)),
    };
    let tg = match arg & 0xff_ffff_ffff {
        0 => None,
        m => Some(PermId((m - 1) as u32)),
    };
    if g.perm(src).plus <= 0 || !on_bf_of(g, p, src) {
        return Ok(false);
    }
    let ll = crate::engine::life::has_lifelink(g, src); // read before the counter is paid
    g.perm_mut(src).plus -= 1;
    let imp = if lethal.is_some() { 8.0 } else { 3.0 };
    if !ability_window(g, p, Some(src), "1 damage", Some(imp), None)? {
        return Ok(true);
    }
    let mut dealt = 0;
    if let Some(q) = lethal.filter(|&q| g.player(q).alive) {
        dealt = crate::engine::life::lose_life_dealt(g, q, 1, Some(p), "triggers", None)?;
    } else if let Some(m) = tg.filter(|&m| g.perm(m).on_bf) {
        dealt = crate::engine::life::removal_damage(g, p, Some(src), m, 1, None)?;
    }
    crate::engine::life::lifelink(g, src, ll, dealt)?;
    if etgh(g, src) <= 0 {
        die(g, src, "sba")?;
    }
    Ok(true)
}

// ------------------------------------------------------------------ Strip Mine
/// the key lands Strip Mine goes for first
const STRIP_FIRST: [&str; 6] = [
    "Gaea's Cradle",
    "Cabal Coffers",
    "Serra's Sanctum",
    "Tolarian Academy",
    "Itlimoc, Cradle of the Sun",
    "Nykthos, Shrine to Nyx",
];

/// {T}, sacrifice: destroy target land (an opponent's key land: Cradle, Coffers, Urborg, Tomb ...)
fn strip(g: &mut Game, l: PermId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(l).tapped {
        return Ok(vec![]);
    }
    let mut tg: Vec<(PlayerId, PermId)> = vec![];
    for q in g.opps(p) {
        for &x in &g.player(q).lands {
            if crate::impls::lands::KEY_LANDS.contains(&&*g.db.get(g.perm(x).card()).name) {
                tg.push((q, x));
            }
        }
    }
    let Some((_, x)) =
        first_max(&tg, |(q, x)| (STRIP_FIRST.contains(&&*g.db.get(g.perm(x).card()).name), threat(g, p, q)))
    else {
        return Ok(vec![]);
    };
    Ok(vec![Opt {
        utility: 3.0,
        label: format!("Strip Mine -> {}", g.db.get(g.perm(x).card()).name),
        act: Some(Action::Plan { f: strip_go, arg: ((x.0 as i64) << 32) | l.0 as i64 }),
    }])
}

fn strip_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (l, x) = (PermId(arg as u32), PermId((arg >> 32) as u32));
    let q = g.perm(x).owner;
    if !g.player(p).lands.contains(&l) || !g.player(q).lands.contains(&x) {
        return Ok(false);
    }
    let cd = g.perm(l).real_card();
    crate::engine::turn::remove_land(g, p, l, Some(crate::engine::zones::Zone::Gy));
    let xn = g.db.get(g.perm(x).card()).name.to_string();
    crate::glog!(g, "  {} sacrifices Strip Mine: destroy {xn} ({})", g.player(p).name, g.player(q).name);
    if ability_window_card(g, p, cd, &format!("destroy {xn}"), None, None)? && g.player(q).lands.contains(&x) {
        crate::impls::fixes::destroy_land(g, q, x)?;
    }
    Ok(true)
}

// ------------------------------------------------------------------ Necromancy: the flash mode
/// mine.card_etb_value: enters-the-battlefield value of a creature card (for a flashed-in Necromancy, which keeps
/// nothing else)
pub fn card_etb_value(g: &Game, c: CardId) -> f64 {
    let t = &g.db.get(c).tags;
    let mut v = ETB_VALUE.iter().filter(|(k, _)| t.has(*k)).map(|x| x.1).psum();
    v += token_etb_value(t); // only Sephiroth's flashed-in Necromancy asks
    if t.has(Tag::Draw) {
        v += 1.5 * t.int_or_0(Tag::Draw) as f64;
    }
    v
}

/// reanimates at sorcery speed (the aura is abstracted: the creature stays); flashed in at the end of an opponent's
/// turn for an enters-the-battlefield creature (Atraxa, Grand Unifier), which is sacrificed at cleanup and goes back
/// to the graveyard
fn necro_flash(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some()
        || g.player(p).key != "seph"
        || g.active == Some(p)
        || !g.player(p).hand.contains(&c)
        || !crate::engine::mana::can_pay_cast(g, p, c, 2, "B")
    {
        return Ok(vec![]);
    }
    let mut tg: Vec<(f64, CardId, PlayerId)> = vec![];
    for q in g.players.iter().filter(|q| q.alive) {
        for &x in &q.gy {
            if g.db.get(x).creature {
                tg.push((card_etb_value(g, x), x, q.id));
            }
        }
    }
    tg.retain(|t| t.0 >= 4.0);
    let Some((val, cd, src)) = first_max(&tg, |t| t.0) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: 1.5 + 0.5 * val,
        label: format!("Necromancy (flash) -> {}", g.db.get(cd).name),
        act: Some(Action::Plan { f: necro_flash_go, arg: c.0 as i64 | (cd.0 as i64) << 16 | (src.0 as i64) << 32 }),
    }])
}

fn necro_flash_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, cd, src) = (CardId(arg as u16), CardId((arg >> 16) as u16), PlayerId((arg >> 32) as u8));
    if !g.player(p).hand.contains(&c)
        || !g.player(src).gy.contains(&cd)
        || !crate::engine::mana::can_pay_cast(g, p, c, 2, "B")
    {
        return Ok(false);
    }
    if !crate::engine::mana::pay_cast(g, p, c, 2, "B")?.checked() {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.cast_names.insert(c);
    crate::glog!(g, "  {} flashes in Necromancy for {}", g.player(p).name, g.db.get(cd).name);
    let aimed = Ctx { rean_target: Some(cd), rean_src: Some(src), ..Ctx::default() };
    let Some((who, now)) = cast_window(g, p, c, "hand", aimed, 6.0, vec![])? else { return Ok(true) };
    let (cd, src) = (now.rean_target.unwrap_or(cd), now.rean_src.unwrap_or(src));
    if !g.hooks.is_empty() && crate::cardcode::gy_response(g, who, 6.0, src)? {
        g.player_mut(p).gy.push(c);
        return Ok(true);
    }
    let n0 = g.player(who).perms.len();
    crate::ai::seph_rean_resolve(g, who, c, &now)?;
    let new: Vec<PermId> = g.player(who).perms.iter().skip(n0).copied().filter(|&m| g.perm(m).cd == Some(cd)).collect();
    for m in new {
        die(g, m, "sac")?; // cast when a sorcery couldn't be: sacrificed at cleanup
    }
    g.player_mut(p).gy.push(c);
    check_state(g)?;
    Ok(true)
}

// ------------------------------------------------------------------ Summon: Bahamut (a Saga creature)
pub const BAHAMUT: &str = "Summon: Bahamut";

fn bahamut_ch(n: i64) -> &'static str {
    match n {
        1 => "chapter I: destroy a nonland permanent",
        2 => "chapter II: destroy a nonland permanent",
        3 => "chapter III: draw two cards",
        _ => "chapter IV: Mega Flare",
    }
}

/// mine.bahamut_target: chapters I and II: the most threatening opposing nonland permanent it can destroy
pub fn bahamut_target(g: &Game, p: PlayerId) -> Option<PermId> {
    let tg = legal_targets(g, p, "destroy", "nl", false, None);
    first_max(&tg, |m| (pval(g, m), threat(g, p, g.perm(m).owner)))
}

/// mine.mega_flare: chapter IV's damage to each opponent: the total mana value of the other permanents p controls
pub fn mega_flare(g: &Game, p: PlayerId, src: PermId) -> i32 {
    g.player(p)
        .perms
        .iter()
        .filter(|&&m| m != src && !g.perm(m).phased)
        .filter_map(|&m| g.perm(m).cd)
        .map(|c| g.db.get(c).cmc as i32)
        .sum()
}

/// mine.flare_strong: Mega Flare would kill an opponent, or deal 10 or more to each
pub fn flare_strong(g: &Game, p: PlayerId, m: PermId) -> bool {
    let x = mega_flare(g, p, m);
    x >= 10 || g.opps(p).any(|q| crate::engine::life::damage_kills(g, Some(p), Some(m), q, x))
}

fn lore(g: &Game, m: PermId) -> Option<i64> {
    g.perm(m).data.get(DataKey::Lore).map(Val::int)
}

/// mine.bahamut_restart: blinking it: a new object at chapter I (another destroy now, II and III again) that isn't
/// sacrificed after IV. Not while a strong Mega Flare is next
pub fn bahamut_restart(g: &Game, p: PlayerId, m: PermId) -> f64 {
    let lo = lore(g, m).unwrap_or(1);
    if lo >= 3 && flare_strong(g, p, m) {
        return 0.0;
    }
    let t = bahamut_target(g, p);
    1.0 + t.map_or(0.0, |t| 5.0f64.min(pval(g, t))) + (lo - 1) as f64
}

/// chapters I and II, "destroy up to one target nonland permanent": the target is named as the chapter goes on the
/// stack (CR 603.3d). The AI's is `bahamut_target`. `entering`: chapter I, whose enters statistic is counted here, once,
/// after the window (a probe stops there), countered or not
fn bahamut_destroy(g: &mut Game, p: PlayerId, src: PermId, n: i64, entering: bool) -> Res {
    let cands = |g: &Game| -> Vec<Tgt> {
        g.players
            .iter()
            .filter(|q| q.alive)
            .flat_map(|q| q.perms.iter().copied())
            .filter(|&m| !g.perm(m).phased && !untargetable(g, m) && !ptypes(g, m).has(Types::LAND))
            .map(Tgt::Perm)
            .collect()
    };
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let prompt = format!("Summon: Bahamut, {}: which one?", bahamut_ch(n));
    let slot = Slot::up_to(1, &prompt, &cands, &legal);
    let ai = |g: &Game| Some(bahamut_target(g, p).map_or_else(TrigChoice::none, TrigChoice::of_perm));
    let choice = target_window(g, p, Some(src), bahamut_ch(n), Some(5.0), &Spec::single(&slot), &ai)?;
    if entering {
        g.player_mut(p).stat("bahamut_enters", 1);
    }
    let Some(choice) = choice else { return Ok(()) };
    g.player_mut(p).stat("bahamut_chapters", 1);
    if let Some(t) = choice.perm(0) {
        apply_removal(g, Some(p), t, "destroy", None)?;
    }
    Ok(())
}

/// mine._bahamut_chapter: chapters III and IV, as they resolve
fn bahamut_chapter(g: &mut Game, p: PlayerId, src: PermId, n: i64) -> Res {
    g.player_mut(p).stat("bahamut_chapters", 1);
    if n == 3 {
        draw(g, p, 2, false)?;
    } else {
        let x = mega_flare(g, p, src);
        crate::glog!(g, "    Mega Flare: {x} damage to each opponent");
        let alive: Vec<PlayerId> = g.opps(p).collect();
        for &q in &alive {
            lose_life(g, q, x, Some(p), "triggers", None)?;
        }
        let pl = g.player_mut(p);
        pl.stat("bahamut_flare", 1);
        pl.stat("bahamut_flare_dmg", x as i64);
        check_state(g)?;
        let kills = alive.iter().filter(|&&q| !g.player(q).alive).count() as i64;
        g.player_mut(p).stat("bahamut_flare_kills", kills);
    }
    Ok(())
}

/// it enters with a lore counter (AS_ENTERS), so chapter I triggers: cast, reanimated or blinked alike
fn bahamut_enters(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = g.perm(src).owner;
    bahamut_destroy(g, o, src, 1, true)
}

/// after your draw step: a lore counter
fn bahamut_main1(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p == g.perm(src).owner && lore(g, src).is_some() {
        bahamut_lore(g, p, src)?;
    }
    Ok(())
}

/// mine.bahamut_lore: a lore counter (after your draw step, or proliferated): that chapter triggers; sacrificed once
/// IV has resolved
pub fn bahamut_lore(g: &mut Game, p: PlayerId, src: PermId) -> Res {
    let n = lore(g, src).unwrap_or(0) + 1;
    g.perm_mut(src).data.set(DataKey::Lore, Val::Int(n));
    if n <= 2 {
        bahamut_destroy(g, p, src, n, false)?;
    } else if n <= 4 && trigger_window(g, p, Some(src), bahamut_ch(n), Some(if n == 4 { 7.0 } else { 5.0 }))? {
        bahamut_chapter(g, p, src, n)?;
    }
    if n >= 4 && on_bf_of(g, p, src) {
        die(g, src, "sac")?;
    }
    Ok(())
}

/// mine.bahamut_wants_lore (CI.SAGA's first function): proliferate adds a lore counter toward chapter II or III, or
/// to IV when Mega Flare is strong
pub fn bahamut_wants_lore(g: &Game, p: PlayerId, m: PermId) -> bool {
    g.perm(m).owner == p && (lore(g, m).unwrap_or(0) < 3 || flare_strong(g, p, m))
}

/// mine._bahamut_proliferated (CI.SAGA's second function): proliferate added a lore counter
pub fn bahamut_proliferated(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    g.player_mut(p).stat("bahamut_proliferated", 1);
    bahamut_lore(g, p, m)
}

/// CI.AS_ENTERS: a lore counter as it enters
fn bahamut_as_enters(g: &mut Game, _p: PlayerId, m: PermId) -> Res {
    g.perm_mut(m).data.set(DataKey::Lore, Val::Int(1));
    Ok(())
}

/// CI.SAGA: a Saga creature with card code (Summon: Bahamut): does it want a proliferated lore counter? None: m is
/// no such Saga (or has no lore counter)
pub fn saga_wants_lore(g: &Game, p: PlayerId, m: PermId) -> Option<bool> {
    if card_name(g, m) != Some(BAHAMUT) || lore(g, m).is_none() {
        return None;
    }
    Some(bahamut_wants_lore(g, p, m))
}

// ======================================================== Veyran
/// mine.spell_copy_value: what one more copy of spell c is worth (Ral's -2, Return the Favor)
pub fn spell_copy_value(g: &Game, p: PlayerId, c: CardId) -> f64 {
    let t = &g.db.get(c).tags;
    let mut v = 1.5 * t.int_or_0(Tag::Draw) as f64
        + if t.str(Tag::Tut).is_some_and(|s| !s.is_empty()) { 2.0 } else { 0.0 }
        + if t.has(Tag::Burn) { 4.0 } else { 0.0 };
    if let Some(rk) = t.str(Tag::Rem) {
        let tg = legal_targets(g, p, rk, t.str(Tag::Tgt).unwrap_or("c"), t.has(Tag::Mv4), Some(c));
        v += tg.iter().filter(|&&m| g.perm(m).owner != p).map(|&m| pval(g, m)).fold(0.0, f64::max);
    }
    if t.has(Tag::Mastery) {
        v += 5.0;
    }
    if t.has(Tag::Jeska) {
        v += 4.0;
    }
    const PAY: [Tag; 4] = [Tag::Ping, Tag::Spelltok, Tag::Spelldraw, Tag::Kiln];
    let n =
        g.player(p).perms.iter().filter(|&&m| g.perm(m).cd.is_some_and(|x| PAY.iter().any(|&k| g.db.get(x).tag(k))));
    v + 1.0 * n.count() as f64
}

// ------------------------------------------------------------------ Muldrotha, the Gravetide
/// mine.MULD_TYPES (but the land): the permanent types Muldrotha lets you cast from the graveyard, in order
const MULD_TYPES: [(&str, Types); 4] =
    [("C", Types::CREATURE), ("A", Types::ARTIFACT), ("E", Types::ENCHANTMENT), ("P", Types::PLANESWALKER)];

/// mine.muldrotha_on: during each of your turns, a land and a permanent spell of each permanent type from your
/// graveyard
pub fn muldrotha_on(g: &Game, p: PlayerId) -> bool {
    g.active == Some(p)
        && g.player(p).perms.iter().any(|&m| {
            let x = g.perm(m);
            card_name(g, m) == Some("Muldrotha, the Gravetide") && !x.phased && !x.neutered
        })
}

/// mine.muld_used: the permanent types used this turn
pub fn muld_used(g: &Game, p: PlayerId) -> Vec<Sym> {
    match &g.player(p).muld_used {
        Some((st, v)) if *st == g.turn_stamp() => v.clone(),
        _ => vec![],
    }
}

/// mine.muld_types: the permanent types of graveyard card c that Muldrotha still lets p play this turn
pub fn muld_types(g: &Game, p: PlayerId, c: CardId) -> Vec<Sym> {
    if !muldrotha_on(g, p) || !g.player(p).gy.contains(&c) {
        return vec![];
    }
    let used = muld_used(g, p);
    let d = g.db.get(c);
    if d.land {
        return if used.contains(&"L") { vec![] } else { vec!["L"] };
    }
    if !d.perm {
        return vec![];
    }
    MULD_TYPES.iter().filter(|(t, ty)| d.types.has(*ty) && !used.contains(t)).map(|x| x.0).collect()
}

/// mine.muld_mark: type t was played this turn
pub fn muld_mark(g: &mut Game, p: PlayerId, t: Sym) {
    let st = g.turn_stamp();
    let pl = g.player_mut(p);
    if !matches!(&pl.muld_used, Some((s, _)) if *s == st) {
        pl.muld_used = Some((st, vec![]));
    }
    let v = &mut pl.muld_used.as_mut().unwrap().1;
    if !v.contains(&t) {
        v.push(t);
    }
}

/// the AI: cast the best permanent card from the graveyard whose type is still unused this turn
fn muldrotha(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner || post.is_none() || !muldrotha_on(g, p) {
        return Ok(vec![]);
    }
    let mut out = vec![];
    for c in g.player(p).gy.clone() {
        let ts = muld_types(g, p, c);
        if ts.is_empty() || g.db.get(c).land || !castable(g, p, c, "gy") {
            continue;
        }
        let (gn, pips) = cost_of(g, p, c).parts();
        if !can_pay_price(g, p, c, gn, &pips, false) {
            continue;
        }
        let v = crate::ai::decks::deck_prio(g, p, c) as f64 / 10.0 + 0.3 * card_worth(g, p, c, true) / 10.0;
        if v <= 0.5 {
            continue;
        }
        let ti = MULD_TYPES.iter().position(|x| x.0 == ts[0]).unwrap();
        out.push(Opt {
            utility: v,
            label: format!("{} from the graveyard (Muldrotha)", g.db.get(c).name),
            act: Some(Action::Plan { f: muldrotha_go, arg: c.0 as i64 | (ti as i64) << 32 }),
        });
    }
    Ok(out)
}

fn muldrotha_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, t) = (CardId(arg as u16), MULD_TYPES[(arg >> 32) as usize].0);
    let (gn, pips) = cost_of(g, p, c).parts();
    if !g.player(p).gy.contains(&c) || !muld_types(g, p, c).contains(&t) || !can_pay_price(g, p, c, gn, &pips, false) {
        return Ok(false);
    }
    if !pay_price(g, p, c, gn, &pips, false)? {
        return Ok(false);
    }
    muld_mark(g, p, t);
    crate::glog!(g, "  {} casts {} from the graveyard (Muldrotha)", g.player(p).name, g.db.get(c).name);
    cast_card(g, p, c, "mgy", Ctx::default())?;
    Ok(true)
}

// ------------------------------------------------------------------ Thousand-Year Storm
/// mine._storm_n: copies: one per instant/sorcery cast before this one this turn; Veyran doubles the trigger
fn storm_n(g: &Game, p: PlayerId) -> i32 {
    storm_copies(g, p) * if has(g, p, Tag::Veyran) { 2 } else { 1 }
}

/// the copies one trigger makes (the trigger queue doubles a cast's trigger for Veyran)
fn storm_copies(g: &Game, p: PlayerId) -> i32 {
    (is_casts(g, p) - 1).max(0)
}

/// the spell being cast now's choices, if it is c (X is copied: Crackle with Power)
fn cast_ctx(g: &Game, c: CardId) -> Option<Ctx> {
    match &g.cur_cast {
        Some((cc, ctx, _)) if *cc == c => Some(ctx.clone()),
        _ => None,
    }
}

/// each instant/sorcery you cast (or cast as a copy) is copied once per instant/sorcery cast before it this turn,
/// twice with Veyran; copies pick new targets and keep X
fn storm(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let p = g.perm(src).owner;
    let d = g.db.get(c);
    if caster != p || !(d.instant || d.sorcery) || g.perm(src).phased || !on_bf_of(g, p, src) {
        return Ok(());
    }
    let n = storm_copies(g, p);
    if n == 0 {
        return Ok(());
    }
    let ctx = cast_ctx(g, c);
    let name = g.db.get(c).name.to_string();
    if !trigger_window(g, p, Some(src), &format!("copy {name} {n} time(s)"), Some(6.0))? {
        return Ok(());
    }
    crate::glog!(g, "    Thousand-Year Storm copies {name} {n} time(s)");
    for _ in 0..n {
        crate::engine::cast::copy_spell(g, p, c, ctx.as_ref(), false)?;
        if g.over {
            return Ok(());
        }
    }
    Ok(())
}

/// a cast copy of a back-face spell (prepared, Lightning Bolt) is an instant/sorcery cast too
fn storm_copycast(g: &mut Game, src: Src, p: PlayerId, effect: u8) -> Res {
    if p != g.perm(src).owner || g.perm(src).phased || storm_n(g, p) == 0 {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "copy the spell", Some(6.0))? {
        return Ok(());
    }
    for _ in 0..storm_n(g, p) {
        magecraft(g, p, None, true)?;
        prepared_effect(g, p, effect)?;
        if g.over {
            return Ok(());
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ Alania, Divergent Storm
/// mine.alania_pick: the AI: which opponent draws the card for a copy of c, or None to decline. A copied counterspell
/// does nothing here, so it isn't worth a card; otherwise the least threatening opponent gets it
fn alania_pick(g: &Game, p: PlayerId, c: CardId, opps: &[PlayerId]) -> Option<PlayerId> {
    if g.db.get(c).tag(Tag::Ctr) {
        return None;
    }
    min_by(opps, |q| threat(g, p, q))
}

/// engine.casts_this_turn with a predicate: p's spells this turn that match
fn casts_matching(g: &Game, p: PlayerId, pred: impl Fn(CardId) -> bool) -> usize {
    match &g.player(p).turn_casts {
        Some((st, cs)) if *st == g.turn_stamp() => cs.iter().filter(|&&c| pred(c)).count(),
        _ => 0,
    }
}

/// your first instant and your first sorcery each turn (any turn): for each trigger (Veyran and Harmonic Prodigy add
/// one each) you may have the least threatening opponent draw a card to copy the spell (not a counterspell); copies
/// pick new targets and keep X. The 'first this turn' check counts spells cast before Alania was out too. The Otter
/// clause is not modeled (no Otters in your decks). A person picks the opponent or declines.
fn alania(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let p = g.perm(src).owner;
    let d = g.db.get(c);
    if caster != p || !(d.instant || d.sorcery) || g.perm(src).phased || !on_bf_of(g, p, src) {
        return Ok(());
    }
    let instant = d.instant;
    if casts_matching(g, p, |x| if instant { g.db.get(x).instant } else { g.db.get(x).sorcery }) != 1 {
        return Ok(());
    }
    let ctx = cast_ctx(g, c);
    let name = g.db.get(c).name.to_string();
    let hum = human_of(g, p).is_some();
    let opps = crate::engine::values::target_opponents(g, p, crate::engine::values::colors_of(g, src));
    if opps.is_empty() || g.over {
        return Ok(());
    }
    if !hum && alania_pick(g, p, c, &opps).is_none() {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), &format!("copy {name}"), None)? {
        return Ok(());
    }
    let opps = crate::engine::values::target_opponents(g, p, crate::engine::values::colors_of(g, src));
    if opps.is_empty() {
        return Ok(());
    }
    let q = if hum { choices::alania(g, p, c, &opps)? } else { alania_pick(g, p, c, &opps) };
    let Some(q) = q else {
        return Ok(());
    };
    draw(g, q, 1, false)?;
    crate::glog!(g, "    Alania: {} draws a card, {} copies {name}", g.player(q).name, g.player(p).name);
    crate::engine::cast::copy_spell(g, p, c, ctx.as_ref(), false)?;
    Ok(())
}

// ------------------------------------------------------------------ Ral, Storm Conduit: loyalty abilities
/// magecraft ping on each cast or copied instant/sorcery (doubled by Veyran); +2 scry 1; -2 copies your next
/// instant/sorcery (used with a spell worth copying in hand)
fn ral(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if p != x.owner || post.is_none() || x.phased || x.loyalty.is_none() || !pw_once(g, src) {
        return Ok(vec![]);
    }
    let loyalty = x.loyalty.unwrap();
    let best = g
        .player(p)
        .hand
        .iter()
        .filter(|&&c| {
            let d = g.db.get(c);
            let (gn, pips) = cost_of(g, p, c).parts();
            (d.instant || d.sorcery) && can_pay_price(g, p, c, gn, &pips, false)
        })
        .map(|&c| spell_copy_value(g, p, c))
        .fold(0.0, f64::max);
    let mut out = vec![Opt {
        utility: 1.0,
        label: "Ral, Storm Conduit +2 (scry 1)".into(),
        act: Some(Action::Ability { src, f: ral_go, arg: 0 }),
    }];
    if loyalty >= 2 && best >= 3.0 {
        out.push(Opt {
            utility: 1.5 + 0.5 * best,
            label: "Ral, Storm Conduit -2 (copy)".into(),
            act: Some(Action::Ability { src, f: ral_go, arg: 1 }),
        });
    }
    Ok(out)
}

fn ral_go(g: &mut Game, src: PermId, p: PlayerId, minus: i64) -> Res<bool> {
    if !on_bf_of(g, p, src) || !pw_once(g, src) {
        return Ok(false);
    }
    let st = g.turn_stamp();
    g.perm_mut(src).data.set(DataKey::Act, Val::Stamp(st));
    let l = g.perm(src).loyalty.unwrap_or(0);
    if minus != 0 {
        g.perm_mut(src).loyalty = Some(l - 2);
        crate::glog!(g, "  {} uses Ral, Storm Conduit -2: the next instant or sorcery is copied", g.player(p).name);
        if l - 2 <= 0 {
            leave(g, src)?;
            to_zone_card(g, src, Zone::Gy);
        }
        let cd = g.perm(src).cd.unwrap();
        if ability_window_card(g, p, cd, "-2", None, None)? {
            g.player_mut(p).ral_copy = Some(g.turn_stamp());
        }
    } else {
        g.perm_mut(src).loyalty = Some(l + 2);
        if ability_window(g, p, Some(src), "+2", None, None)? {
            crate::cardcode::scry(g, p, 1, false)?;
        }
    }
    Ok(true)
}

// ------------------------------------------------------------------ prepared back faces: cast a copy, paying its cost
/// mine.PREPARED: (card, generic, pips, an instant, the back face)
const PREPARED: [(&str, u32, &str, bool, &str); 5] = [
    ("Blazing Firesinger // Seething Song", 2, "R", true, "Seething Song"),
    ("Emeritus of Ideation // Ancestral Recall", 0, "U", true, "Ancestral Recall"),
    ("Sanar, Unfinished Genius // Wild Idea", 3, "UR", false, "Wild Idea"),
    ("Emeritus of Conflict // Lightning Bolt", 0, "R", true, "Lightning Bolt"),
    // the single-faced name the Kefka deck plays
    ("Blazing Firesinger", 2, "R", true, "Seething Song"),
];
/// mine.PAYOFF_TAGS
const PAYOFF_TAGS: [Tag; 7] =
    [Tag::Ping, Tag::Spelltok, Tag::Spelldraw, Tag::Kiln, Tag::Dragoncaller, Tag::Mystic, Tag::Aether];

/// mine._prepared_effect, by the back face's index in PREPARED (Python's closures): Seething Song makes five red,
/// Ancestral Recall draws three, Wild Idea finds an instant or sorcery, Lightning Bolt burns
pub fn prepared_effect(g: &mut Game, p: PlayerId, effect: u8) -> Res {
    match effect {
        0 | 4 => {
            g.player_mut(p).mana.add(Kind::R, 5);
            Ok(())
        }
        1 => draw(g, p, 3, false),
        2 => crate::engine::tutors::tutor(g, p, "is", "Wild Idea"),
        _ => crate::engine::cast::bolt_something(g, p, 3),
    }
}

/// mine._prepared_value
fn prepared_value(g: &Game, p: PlayerId, i: usize) -> f64 {
    let base = 1.2
        * g.player(p)
            .perms
            .iter()
            .filter(|&&m| g.perm(m).cd.is_some_and(|c| PAYOFF_TAGS.iter().any(|&k| g.db.get(c).tag(k))))
            .count() as f64;
    match i {
        0 | 4 => {
            // Seething Song: {2}{R} for five red, worth it to reach a spell
            let tot = total_mana(g, p, false);
            let reach = g.player(p).hand.iter().any(|&c| {
                let cost = cost_of(g, p, c);
                let need = cost.total();
                !g.db.get(c).land && tot < need && need <= tot + 2
            });
            base + if reach { 3.0 } else { 0.0 } - 0.5
        }
        1 => base + 5.0,
        2 => base + 3.0,
        _ => {
            let opps: Vec<PlayerId> = g.opps(p).collect();
            if opps.iter().any(|&q| crate::engine::life::damage_kills(g, Some(p), None, q, 3)) {
                return 10.0;
            }
            let best = opps
                .iter()
                .flat_map(|&q| g.player(q).perms.iter().copied())
                .filter(|&m| g.is_creature(m) && etgh(g, m) <= 3 && !untargetable(g, m))
                .map(|m| pval(g, m))
                .fold(0.0, f64::max);
            base + 0.8 * best
        }
    }
}

fn prepared_index(g: &Game, src: PermId) -> Option<usize> {
    let n = card_name(g, src)?;
    PREPARED.iter().position(|x| x.0 == n)
}

/// mine._prepared_opt: cast a copy of the prepared back face, paying its cost
fn prepared_opt(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner || g.perm(src).phased || !g.perm(src).data.truthy(DataKey::Prepared) {
        return Ok(vec![]);
    }
    let Some(i) = prepared_index(g, src) else { return Ok(vec![]) };
    let (_, gn, pips, instant, spell) = PREPARED[i];
    if post.is_none() && !instant && !has(g, p, Tag::Gandalf) {
        return Ok(vec![]); // Wild Idea is a sorcery
    }
    if !copy_allowed(g, p, spell) || !can_pay(g, p, gn, pips, false) {
        return Ok(vec![]);
    }
    let v = prepared_value(g, p, i);
    if v < 1.0 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: v,
        label: format!("{spell} (prepared copy)"),
        act: Some(Action::Ability { src, f: prepared_go, arg: i as i64 }),
    }])
}

fn prepared_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let (_, gn, pips, instant, spell) = PREPARED[arg as usize];
    if !g.perm(src).data.truthy(DataKey::Prepared) || !copy_allowed(g, p, spell) || !can_pay(g, p, gn, pips, false) {
        return Ok(false);
    }
    if !pay(g, p, gn, pips, false)?.ok() {
        return Ok(false);
    }
    g.perm_mut(src).data.set(DataKey::Prepared, Val::Bool(false));
    match spell {
        // the targeted ones name their target as the copy is cast (CR 601.2c)
        "Ancestral Recall" => {
            let aim = Ctx { face: Some(p), ..Ctx::default() };
            cast_copy_aimed(g, p, Some(arg as u8), Some(spell), instant, 4.0, aim, &mut |g, _, now| match now.face {
                Some(q) => draw(g, q, 3, false),
                None => Ok(()),
            })?;
        }
        "Lightning Bolt" => {
            let aim = match crate::engine::cast::bolt_pick(g, p, 3, None) {
                Some((m, q)) => Ctx { target: m, face: q, ..Ctx::default() },
                None => Ctx::default(),
            };
            cast_copy_aimed(g, p, Some(arg as u8), Some(spell), instant, 4.0, aim, &mut |g, who, now| {
                if let Some(m) = now.target {
                    apply_removal(g, Some(who), m, "dmg3", None)
                } else if let Some(q) = now.face {
                    lose_life(g, q, 3, Some(who), "burn", None)
                } else {
                    Ok(())
                }
            })?;
        }
        _ => cast_copy(g, p, Some(arg as u8), Some(spell), instant, 4.0)?,
    }
    Ok(true)
}

/// may p cast a copy of the spell `spell` now: Silence, Drannith Magistrate and the like forbid it as they forbid any
/// cast. Asked before the copy is offered or paid for
pub fn copy_allowed(g: &Game, p: PlayerId, spell: &str) -> bool {
    g.db.id(spell).is_none_or(|c| crate::engine::cast::cast_allowed(g, p, c, "copy"))
}

/// engine.cast_copy: 'You may cast a copy of ...' (a back-face instant/sorcery): a real cast (magecraft, opponents'
/// cast triggers, Thousand-Year Storm), no card moves. Named, it goes on the stack, where it can be countered.
/// `effect` is the copy's effect (prepared_effect's number).
pub fn cast_copy(g: &mut Game, p: PlayerId, effect: Option<u8>, name: Option<&str>, instant: bool, imp: f64) -> Res {
    cast_copy_with(g, p, effect, name, instant, imp, &mut |g, who| match effect {
        Some(e) => prepared_effect(g, who, e),
        None => Ok(()),
    })
}

/// cast_copy with the copy's effect given as a closure (a person's chosen targets); `effect` is the number the
/// Thousand-Year Storm hook copies, if the closure is one of prepared_effect's
pub fn cast_copy_with(
    g: &mut Game,
    p: PlayerId,
    effect: Option<u8>,
    name: Option<&str>,
    instant: bool,
    imp: f64,
    run: &mut dyn FnMut(&mut Game, PlayerId) -> Res,
) -> Res {
    cast_copy_aimed(g, p, effect, name, instant, imp, Ctx::default(), &mut |g, who, _| run(g, who))
}

/// the permanent a cast copy targets among `cands`: a person's choice (None: they cancel), the AI's the first
pub(crate) fn copy_target(g: &Game, p: PlayerId, cands: &[PermId], prompt: &str) -> Res<Option<PermId>> {
    if !crate::human::is_human(g, p) {
        return Ok(cands.first().copied());
    }
    let labels: Vec<String> =
        cands.iter().map(|&m| crate::human::legal::describe_target(g, p, crate::human::Target::Perm(m))).collect();
    let k = choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)?;
    Ok(k.and_then(|k| cands.get(k).copied()))
}

/// `cast_copy_with` for a copy with targets: `aim` holds them as the copy is cast (CR 601.2c, 707.12), on its stack
/// item, where they can be answered and changed; `run` gets what the item holds as it resolves. With its one target no
/// longer legal it does nothing (CR 608.2b). What more the card's words ask of the target is `run`'s to check
#[allow(clippy::too_many_arguments)]
pub fn cast_copy_aimed(
    g: &mut Game,
    p: PlayerId,
    effect: Option<u8>,
    name: Option<&str>,
    _instant: bool,
    imp: f64,
    aim: Ctx,
    run: &mut dyn FnMut(&mut Game, PlayerId, &Ctx) -> Res,
) -> Res {
    if name.is_some_and(|n| !copy_allowed(g, p, n)) {
        return Ok(());
    }
    // a named copy goes on the stack, under its cast triggers (below); `run` acts for whoever controls it as it resolves
    // what was paid for the prepared copy is what was spent on it
    let mut aim = aim;
    (aim.mana_spent, aim.mana_colored) = crate::engine::cast::take_mana_record(g, p);
    let spell = name.map(|name| {
        crate::glog!(g, "  {} casts a copy of {name}", g.player(p).name);
        let c = g.db.id(name).expect("the back face is in the card data or made by the engine (cards::engine_made)");
        crate::engine::stack::cast_push(g, p, c, "copy", aim.clone(), imp, vec![])
    });
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    crate::engine::cast::count_is_cast(g, p);
    magecraft(g, p, None, false)?;
    crate::engine::cast::reservoir(g, p, true)?;
    if !g.hooks.is_empty()
        && let Some(e) = effect
    {
        fire_trigger(g, Event::Copycast, Call::Copycast { p, effect: e })?; // Thousand-Year Storm
    }
    for q in g.opps(p).collect::<Vec<_>>() {
        for _ in 0..crate::engine::values::sources(g, q, Tag::Sauron).len() {
            amass(g, q, 1)?;
        }
        for _ in 0..crate::engine::values::sources(g, q, Tag::Rhystic).len() {
            if crate::cardcode::rhystic_unpaid(g, p)? {
                draw(g, q, 1, false)?;
            }
        }
    }
    let (mut who, mut now) = (p, aim);
    if let Some(spell) = spell {
        crate::engine::stack::flush_above(g, &spell)?;
        let Some((by, held)) = crate::engine::stack::cast_finish(g, p, spell)? else { return check_state(g) };
        (who, now) = (by, held);
    }
    let colors = name.and_then(|n| g.db.id(n)).map_or(crate::cards::Colors::NONE, |c| g.db.get(c).colors);
    let gone = now.target.is_some_and(|m| {
        let x = g.perm(m);
        !x.on_bf || x.phased || !crate::engine::values::may_target(g, who, colors, m)
    }) || now.face.is_some_and(|q| !crate::engine::values::may_target_player(g, who, q, colors));
    if gone {
        crate::glog!(g, "    {}: its target can no longer be targeted: it does nothing", name.unwrap_or("the copy"));
    } else {
        run(g, who, &now)?;
    }
    check_state(g)
}

/// whenever it attacks: exile eight cards from your graveyard to prepare it again. A person picks the eight (or
/// declines).
fn ideation_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if g.perm(src).owner != p
        || !atk.contains(&src)
        || g.perm(src).data.truthy(DataKey::Prepared)
        || g.player(p).gy.len() < 8
    {
        return Ok(vec![]);
    }
    if !trigger_window(g, p, Some(src), "exile eight cards to prepare it", None)? {
        return Ok(vec![]);
    }
    if g.player(p).gy.len() < 8 {
        return Ok(vec![]);
    }
    let mut ex: Vec<((bool, f64), CardId)> = g
        .player(p)
        .gy
        .iter()
        .map(|&c| ((g.db.get(c).instant || g.db.get(c).sorcery, card_worth(g, p, c, true)), c))
        .collect();
    ex.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut ex: Vec<CardId> = ex.iter().take(8).map(|x| x.1).collect();
    if human_of(g, p).is_some() {
        let gy = g.player(p).gy.clone();
        let prompt = "Emeritus of Ideation attacks: exile eight cards from your graveyard to prepare it?";
        ex = cards::pick_exile(g, p, &gy, 8, prompt, &ex)?;
        if ex.is_empty() {
            return Ok(vec![]);
        }
    }
    let pl = g.player_mut(p);
    for &c in &ex {
        remove_card(&mut pl.gy, c);
        pl.exile.push(c);
    }
    g.perm_mut(src).data.set(DataKey::Prepared, Val::Bool(true));
    crate::glog!(g, "    {} exiles eight cards: Emeritus of Ideation is prepared", g.player(p).name);
    Ok(vec![])
}

// ------------------------------------------------------------------ card selection
/// mine._top: the top n cards, taken off the library (the top first)
fn top(g: &mut Game, p: PlayerId, n: usize) -> Vec<CardId> {
    let k = n.min(g.player(p).library.len());
    (0..k).map(|_| g.player_mut(p).library.pop().unwrap()).collect()
}

/// the cards best first by topdeck.desire (Python's stable `sorted(.., key=lambda x: -desire(x))`)
fn by_desire(g: &Game, p: PlayerId, cs: Vec<CardId>) -> Vec<CardId> {
    let mut k: Vec<(f64, CardId)> = cs.into_iter().map(|c| (-crate::ai::topdeck::desire(g, p, c), c)).collect();
    k.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    k.into_iter().map(|x| x.1).collect()
}

/// top three: the best to hand, the next exiled and playable this turn, the last to the bottom (a person picks).
fn iteration(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    if human_of(g, p).is_some() {
        cards::expressive_iteration(g, p)?;
        return Ok("gy");
    }
    let t = top(g, p, 3);
    let t = by_desire(g, p, t);
    if t.is_empty() {
        return Ok("gy");
    }
    let pl = g.player_mut(p);
    pl.hand.push(t[0]);
    if t.len() >= 2 {
        pl.hand.push(t[1]);
        pl.impulse.push(t[1]); // exiled, may play it this turn
    }
    if t.len() >= 3 {
        pl.library.insert(0, t[2]);
    }
    Ok("gy")
}

/// take k of the top n to hand, the rest to the bottom
fn look_and_take(g: &mut Game, p: PlayerId, n: usize, k: usize) {
    let t = top(g, p, n);
    let t = by_desire(g, p, t);
    let k = k.min(t.len());
    let pl = g.player_mut(p);
    pl.hand.extend(&t[..k]);
    pl.library.splice(0..0, t[k..].iter().copied());
}

/// top three: one to hand (two with an instant and a sorcery in the graveyard), the rest to the bottom.
/// (A person picks.)
fn flow(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let gy = &g.player(p).gy;
    let k = if gy.iter().any(|&x| g.db.get(x).instant) && gy.iter().any(|&x| g.db.get(x).sorcery) { 2 } else { 1 };
    if human_of(g, p).is_some() {
        cards::look_and_take(g, p, 3, k, "Flow State")?;
        return Ok("gy");
    }
    look_and_take(g, p, 3, k);
    Ok("gy")
}

/// top five: the best two to hand, the rest to the bottom (a person picks).
fn stock(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    if human_of(g, p).is_some() {
        cards::look_and_take(g, p, 5, 2, "Stock Up")?;
        return Ok("gy");
    }
    look_and_take(g, p, 5, 2);
    Ok("gy")
}

/// draws three when any graveyard has twenty or more cards, else one
fn visions(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let n = if g.players.iter().any(|q| q.gy.len() >= 20) { 3 } else { 1 };
    draw(g, p, n, false)?;
    Ok("gy")
}

/// bounces a nonland permanent, then surveil 1
fn betrayal(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    if let Some(t) = ctx.target
        && g.perm(t).on_bf
    {
        apply_removal(g, Some(p), t, "bounce", Some(c))?;
    }
    crate::cardcode::scry(g, p, 1, true)?;
    Ok("gy")
}

/// the AI's mode and targets as it casts Prismari Charm, the best of the three: ping one or two X/1s (or a player at
/// 1), bounce an opposing commander or token, or surveil 2 and draw
pub(crate) fn prismari_picks(
    g: &Game,
    p: PlayerId,
    _c: CardId,
    _ctx: &Ctx,
) -> (Vec<usize>, Vec<crate::impls::slotted::Pick>) {
    let opps: Vec<PlayerId> = g.opps(p).collect();
    let mut x1: Vec<(f64, PermId)> = opps
        .iter()
        .flat_map(|&q| g.player(q).perms.iter().copied())
        .filter(|&m| g.is_creature(m) && etgh(g, m) <= 1 && pval(g, m) >= 2.0 && !untargetable(g, m))
        .map(|m| (-pval(g, m), m))
        .collect();
    x1.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    let mut faces = crate::engine::choice::target_opps(g, p);
    faces.retain(|&q| crate::engine::life::damage_kills(g, Some(p), None, q, 1));
    // the permanents it names, with the wards it can pay together
    let x1: Vec<PermId> = x1.into_iter().map(|x| x.1).collect();
    let x1 = crate::engine::ward::pick_n(g, p, &x1, 2 - faces.len().min(2));
    let ping_v = x1.iter().map(|&m| pval(g, m)).psum() + 10.0 * faces.len() as f64;
    let bn: Vec<PermId> = opps
        .iter()
        .flat_map(|&q| g.player(q).perms.iter().copied())
        .filter(|&m| !untargetable(g, m) && !g.perm(m).phased && (g.perm(m).is_cmd || g.perm(m).token))
        .collect();
    let bv = |m: PermId| pval(g, m) * if g.perm(m).is_cmd { 1.5 } else { 1.0 };
    let mut bn = bn;
    bn.retain(|&m| crate::engine::ward::pays_all(g, p, &[m]));
    let b = first_max(&bn, bv);
    let bounce_v = b.map_or(0.0, bv);
    if ping_v >= 4.0f64.max(bounce_v) {
        let faces = faces.into_iter().take(2).map(|q| (None, Some(q)));
        (vec![1], faces.chain(x1.into_iter().map(|m| (Some(m), None))).take(2).collect())
    } else if bounce_v >= 6.0 {
        (vec![2], vec![(b, None)])
    } else {
        (vec![0], vec![])
    }
}

/// Prismari Charm as it resolves, the mode and targets of the cast
fn charm(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let person = human_of(g, p).is_some();
    let picks = ctx.slots.clone();
    match ctx.modes.as_deref() {
        Some(&[1]) => {
            let perms: Vec<PermId> = picks.iter().filter_map(|x| x.0).collect();
            // every ward is settled before the first damage: an unpaid one counters all of it
            crate::engine::damage::with_targets(g, p, &perms, |g| {
                for &(m, q) in &picks {
                    if person {
                        let t = m.map(crate::human::Target::Perm).or(q.map(crate::human::Target::Player));
                        if let Some(t) = t {
                            cards::damage(g, p, t, 1, "Prismari Charm", "burn")?;
                        }
                    } else if let Some(q) = q {
                        lose_life(g, q, 1, Some(p), "burn", None)?;
                    } else if let Some(m) = m.filter(|&m| g.perm(m).on_bf) {
                        apply_removal(g, Some(p), m, "dmg1", Some(c))?;
                    }
                }
                Ok(())
            })?;
        }
        Some(&[2]) => {
            if let Some(m) = picks.iter().find_map(|x| x.0).filter(|&m| g.perm(m).on_bf) {
                apply_removal(g, Some(p), m, "bounce", Some(c))?;
            }
        }
        _ => {
            if person {
                crate::human::choices::scry(g, p, 2, true)?;
            } else {
                crate::cardcode::scry(g, p, 2, true)?;
            }
            draw(g, p, 1, false)?;
        }
    }
    Ok("gy")
}

// ------------------------------------------------------------------ Reenact the Crime
/// mine.gy_this_turn: (card, owner) for every card put into a graveyard this turn (after each turn's start snapshot)
pub fn gy_this_turn(g: &Game) -> Vec<(CardId, PlayerId)> {
    let mut out = vec![];
    for q in &g.players {
        let mut left = q.gy_start.clone();
        for &x in &q.gy {
            if let Some(i) = left.iter().position(|&y| y == x) {
                left.swap_remove(i);
            } else {
                out.push((x, q.id));
            }
        }
    }
    out
}

/// mine.reenact_target: the best nonland card put into a graveyard this turn
pub fn reenact_target(g: &Game, p: PlayerId, exclude: Option<CardId>) -> Option<(CardId, PlayerId)> {
    let cands: Vec<(CardId, PlayerId)> = gy_this_turn(g)
        .into_iter()
        .filter(|&(x, _)| !g.db.get(x).land && Some(x) != exclude && !g.db.get(x).tag(Tag::Crackle))
        .collect();
    first_max(&cands, |(x, _)| card_worth(g, p, x, false))
}

/// exiles the best nonland card put into a graveyard this turn and casts a copy for free (cast only when there is
/// one)
fn reenact(g: &mut Game, p: PlayerId, c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let Some((x, q)) = reenact_target(g, p, Some(c)) else { return Ok("gy") }; // no legal target: it does nothing
    let pl = g.player_mut(q);
    remove_card(&mut pl.gy, x);
    pl.exile.push(x);
    crate::glog!(g, "    Reenact the Crime copies {}", g.db.get(x).name);
    crate::engine::cast::copy_spell(g, p, x, None, true)?;
    Ok("gy")
}

// ------------------------------------------------------------------ Return the Favor (spree)
/// +{1}: copy target instant or sorcery spell: your own big spell
pub(crate) fn rtf_copy(g: &mut Game, c: CardId, p: PlayerId, spell: CardId) -> Res {
    let sd = g.db.get(spell);
    if g.in_rtf
        || !g.player(p).hand.contains(&c)
        || !(sd.instant || sd.sorcery)
        || spell == c
        || !crate::engine::cast::castable(g, p, c, "hand")
    {
        return Ok(());
    }
    if spell_copy_value(g, p, spell) < 5.0 || !crate::engine::mana::can_pay_cast(g, p, c, 1, "RR") {
        return Ok(());
    }
    g.in_rtf = true;
    let r = rtf_copy_go(g, c, p, spell);
    g.in_rtf = false;
    r
}

fn rtf_copy_go(g: &mut Game, c: CardId, p: PlayerId, spell: CardId) -> Res {
    let item = crate::engine::stack::spell_item_of(g, spell);
    remove_card(&mut g.player_mut(p).hand, c);
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.cast_names.insert(c);
    crate::glog!(g, "  {} casts Return the Favor: copy {}", g.player(p).name, g.db.get(spell).name);
    if let Some((who, _)) = cast_window(g, p, c, "hand", Ctx::default(), 5.0, vec![])? {
        if crate::engine::stack::still_copyable(g, item) {
            let ctx = cast_ctx(g, spell);
            crate::engine::cast::copy_spell(g, who, spell, ctx.as_ref(), false)?;
        }
        g.player_mut(p).gy.push(c);
    }
    Ok(())
}

/// mine._cast_response: cast c from hand as a response (paid unless free): its cast triggers (magecraft, Veyran)
/// happen. Some: it resolves, for that player (its caster, or whoever took it)
fn cast_response(g: &mut Game, owner: PlayerId, c: CardId, cost: Option<&Cost>) -> Res<Option<PlayerId>> {
    if !g.player(owner).hand.contains(&c)
        || !crate::engine::cast::castable(g, owner, c, "hand")
        || (cost.is_none() && crate::engine::cast::ai_wastes_free_cast(g, owner, c))
    {
        return Ok(None);
    }
    if let Some(cost) = cost {
        if !can_pay_spell(g, owner, c, cost, false) || !pay_spell(g, owner, c, cost, false)?.ok() {
            return Ok(None);
        }
    } else if !crate::engine::cast::pay_free(g, owner, c, "hand")?.ok() {
        return Ok(None); // cast free: a cost increase is unpaid
    }
    let pl = g.player_mut(owner);
    remove_card(&mut pl.hand, c);
    pl.spells_this_turn += 1;
    pl.cast_names.insert(c);
    pl.stat("spells_cast", 1);
    let Some((who, _)) = cast_window(g, owner, c, "hand", Ctx::default(), 4.0, vec![])? else { return Ok(None) };
    g.player_mut(owner).gy.push(c);
    Ok(Some(who))
}

/// Deflecting Swat answering removal aimed at the owner's key permanent (any deck holding it: `ai::decks::protect_response`)
pub fn deflecting_swat(
    g: &mut Game,
    owner: PlayerId,
    m: PermId,
    kind: Sym,
    actor: Option<PlayerId>,
    spell: Option<CardId>,
) -> Res<bool> {
    if (pval(g, m) < 4.0 && !g.perm(m).is_cmd)
        || !spell.is_some()
        || !actor.is_some_and(|a| a != owner)
        || matches!(kind, "edict" | "wipe")
    {
        return Ok(false);
    }
    veyran_protect_swat(g, owner, kind, actor.unwrap(), spell.unwrap())
}

// ------------------------------------------------------------------ Veyran's utility lands (end of an opponent's turn)
/// {1}{U}{R}, {T}: draw a card, then discard a card (with mana left over at the end of an opponent's turn)
fn lighthouse(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some() || g.perm(l).tapped || g.active == Some(p) || !can_pay_without(g, p, l, 1, "UR") {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.2,
        label: "Desolate Lighthouse loot".into(),
        act: Some(Action::Plan { f: lighthouse_go, arg: l.0 as i64 }),
    }])
}

fn lighthouse_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    if !g.player(p).lands.contains(&l) || g.perm(l).tapped || !pay_without(g, p, l, 1, "UR")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    crate::glog!(g, "  {} loots with Desolate Lighthouse", g.player(p).name);
    let cd = g.perm(l).card();
    if ability_window_card(g, p, cd, "draw, then discard", None, None)? {
        draw(g, p, 1, false)?;
        discard_worst(g, p, 1)?;
    }
    Ok(true)
}

/// {2}{U}{R}, {T}: surveil 1 (with mana left over at the end of an opponent's turn)
fn summit(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some() || g.perm(l).tapped || g.active == Some(p) || !can_pay_without(g, p, l, 2, "UR") {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 0.6,
        label: "Spectacle Summit surveil".into(),
        act: Some(Action::Plan { f: summit_go, arg: l.0 as i64 }),
    }])
}

fn summit_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    if !g.player(p).lands.contains(&l) || g.perm(l).tapped || !pay_without(g, p, l, 2, "UR")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    let cd = g.perm(l).card();
    if ability_window_card(g, p, cd, "surveil 1", None, None)? {
        crate::cardcode::scry(g, p, 1, true)?;
    }
    Ok(true)
}

// ======================================================== the rest of the Sauron section (cards in no list now)
/// mine.helm_hexproof: Champion's Helm gives hexproof while the creature is legendary
pub fn helm_hexproof(g: &Game, m: PermId) -> bool {
    equipped(g, m, Tag::Helm) && is_legendary(g, m)
}

/// names Orc: each other Orc (and every new Orc Army) enters with an additional +1/+1 counter
fn mimic(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src && g.perm(m).owner == g.perm(src).owner && g.is_creature(m) && orcish(g, m) {
        repl::put_plus(g, m, 1);
    }
    Ok(())
}

/// draws for each creature of yours that deals combat damage to a player
fn recon(g: &mut Game, src: Src, p: PlayerId, _a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if p == g.perm(src).owner && trigger_window(g, p, Some(src), "draw a card", None)? {
        draw(g, p, 1, false)?;
    }
    Ok(())
}

/// cycling {2} when few creatures would connect
fn recon_cycle(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some() || !g.player(p).hand.contains(&c) || !can_pay(g, p, 2, "", false) {
        return Ok(vec![]);
    }
    if g.player(p).perms.iter().filter(|&&m| g.is_creature(m)).count() >= 2 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.0,
        label: "cycle Reconnaissance Mission".into(),
        act: Some(Action::Use { how: crate::hooks::CardUse::Ability, f: recon_cycle_go, arg: c.0 as i64 }),
    }])
}

fn recon_cycle_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !g.player(p).hand.contains(&c) || !can_pay(g, p, 2, "", false) {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    if !pay(g, p, 2, "", false)?.ok() {
        g.player_mut(p).hand.push(c); // unpaid: the card stays in hand
        return Ok(false);
    }
    g.player_mut(p).gy.push(c);
    // cycling is an activated ability: it uses the stack (Rings of Brighthearth may copy it)
    crate::engine::stack::ability_run(g, p, None, Some(c), "cycling: draw a card", None, None, |g| {
        draw(g, p, 1, false)
    })?;
    Ok(true)
}

/// loyalty 3: +1 surveil 2; -1 each opponent discards; -2 returns a creature (mana value 3 or less); -7 an opponent
/// skips 0-5 turns (five coins)
fn ralz(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if p != x.owner || post.is_none() || x.phased || x.loyalty.is_none() || !pw_once(g, src) {
        return Ok(vec![]);
    }
    let loyalty = x.loyalty.unwrap();
    let mut out = vec![Opt {
        utility: 1.0,
        label: "Ral Zarek +1 (surveil 2)".into(),
        act: Some(Action::Ability { src, f: ralz_plus1, arg: 0 }),
    }];
    let black = crate::cards::Colors::from_letters("B");
    let hands = crate::engine::values::target_opponents(g, p, black)
        .into_iter()
        .filter(|&q| !g.player(q).hand.is_empty())
        .count();
    if hands > 0 && loyalty >= 2 {
        out.push(Opt {
            utility: 0.8 + 0.5 * hands as f64,
            label: "Ral Zarek -1 (each opponent discards)".into(),
            act: Some(Action::Ability { src, f: ralz_minus1, arg: 0 }),
        });
    }
    let rc: Vec<CardId> =
        g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).creature && g.db.get(c).cmc <= 3).collect();
    if !rc.is_empty() && loyalty >= 2 {
        let c = first_max(&rc, |c| card_worth(g, p, c, true)).unwrap();
        out.push(Opt {
            utility: 0.8 * card_worth(g, p, c, true) / 2.0,
            label: format!("Ral Zarek -2 -> {}", g.db.get(c).name),
            act: Some(Action::Ability { src, f: ralz_minus2, arg: c.0 as i64 }),
        });
    }
    if loyalty >= 7 && !crate::engine::choice::target_opps(g, p).is_empty() {
        let opps = crate::engine::choice::target_opps(g, p);
        let q = first_max(&opps, |o| threat(g, p, o)).unwrap();
        out.push(Opt {
            utility: 8.0,
            label: format!("Ral Zarek -7 -> {}", g.player(q).name),
            act: Some(Action::Ability { src, f: ralz_minus7, arg: q.0 as i64 }),
        });
    }
    Ok(out)
}

fn ralz_plus1(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !pw_once(g, src) {
        return Ok(false);
    }
    pw_use(g, src, 1)?;
    if ability_window(g, p, Some(src), "+1", None, None)? {
        crate::cardcode::scry(g, p, 2, true)?;
    }
    Ok(true)
}

fn ralz_minus1(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !pw_once(g, src) {
        return Ok(false);
    }
    let cd = g.perm(src).cd.unwrap();
    pw_use(g, src, -1)?;
    if ability_window_card(g, p, cd, "-1", None, None)? {
        for q in crate::engine::values::target_opponents(g, p, crate::cards::Colors::from_letters("B")) {
            let n = crate::engine::values::hand_count(g, q);
            if crate::human::is_human(g, q) {
                crate::engine::cast::discard_worst(g, q, 1)?; // the person chooses the card
            } else if n > 0 {
                let i = g.rng.below(n as u64) as usize;
                discard_index(g, q, i)?;
            }
        }
    }
    Ok(true)
}

fn ralz_minus2(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    if !pw_once(g, src) || !g.player(p).gy.contains(&c) {
        return Ok(false);
    }
    let cd = g.perm(src).cd.unwrap();
    pw_use(g, src, -2)?;
    // (the card is the ability's target on its stack item: CR 602.2b)
    crate::engine::stack::ability_run_cards(g, p, Some(src), Some(cd), "-2", &[(c, p)], |g, now, _| {
        for &(c, _) in now {
            if g.player(p).gy.contains(&c) {
                remove_card(&mut g.player_mut(p).gy, c);
                enter(g, p, c, Enter::default())?;
            }
        }
        Ok(())
    })?;
    Ok(true)
}

fn ralz_minus7(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let q = PlayerId(arg as u8);
    if !pw_once(g, src) {
        return Ok(false);
    }
    let cd = g.perm(src).cd.unwrap();
    pw_use(g, src, -7)?;
    if !ability_window_card(g, p, cd, "-7", Some(10.0), None)? {
        return Ok(true);
    }
    if !crate::engine::values::may_target_player(g, p, q, crate::cards::Colors::from_letters("B")) {
        return Ok(true);
    }
    let n = (0..5).filter(|_| g.rng.random() < 0.5).count() as u32;
    g.player_mut(q).skip_turns += n;
    crate::glog!(g, "  {} uses Ral Zarek -7: {} skips {n} turn(s)", g.player(p).name, g.player(q).name);
    Ok(true)
}

// ------------------------------------------------------------------ lands: Plaza of Heroes, Unclaimed Territory
/// mine.plaza_colors: {C}; any colour for legendary spells; colours among your legendary permanents
fn plaza_colors(g: &Game, p: PlayerId, _l: PermId) -> crate::cards::Colors {
    if restr_ok(g, p, Restr::Legendary) {
        return crate::cards::Colors::ALL; // a legendary spell: any colour
    }
    let mut cols = crate::cards::Colors::NONE;
    for &m in &g.player(p).perms {
        if let Some(cd) = g.perm(m).cd
            && is_legendary(g, m)
        {
            let pips: String = g.db.get(cd).pips.chars().filter(|ch| "WUBRG".contains(*ch)).collect();
            cols = cols.union(crate::cards::Colors::from_letters(&pips));
        }
    }
    cols
}

/// mine.territory_type: the creature type Unclaimed Territory names as it enters: the one most of p's creature cards
/// share. Python works it out once and keeps it (on the player, and on the land as `ctype`); the
/// land's colours are asked without a way to keep it here, so it is worked out each time from the same cards.
pub fn territory_type(g: &Game, p: PlayerId) -> Sym {
    let pl = g.player(p);
    let mut n: IndexMap<&str, usize> = IndexMap::new();
    let cards = pl.library.iter().chain(&pl.hand).chain(&pl.gy).chain(&pl.exile).copied();
    let on_bf = pl.perms.iter().filter_map(|&m| g.perm(m).cd);
    for c in cards.chain(on_bf).chain(std::iter::once(pl.cmd)) {
        let d = g.db.get(c);
        if d.creature {
            for x in d.subtypes.iter() {
                *n.entry(&**x).or_insert(0) += 1;
            }
        }
    }
    match n.iter().min_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0))) {
        Some((t, _)) => intern(t),
        None => "human",
    }
}

/// Cavern of Souls: "as this land enters, choose a creature type". The AI's Cavern uses the deck's most common type
/// (`territory_type`, read when a creature spell is paid for); a person chooses.
fn cavern_etb(g: &mut Game, p: PlayerId, l: PermId) -> Res {
    if crate::human::is_human(g, p) {
        let t = crate::impls::galadriel::choose_type(g, p, "Cavern of Souls")?;
        g.perm_mut(l).data.set(DataKey::Ctype, Val::Str(t));
        crate::glog!(g, "    Cavern of Souls names {t}");
    }
    Ok(())
}

/// mine.territory_colors: {C}, or any colour for a creature spell of the named type (a changeling is every type)
fn territory_colors(g: &Game, p: PlayerId, l: PermId) -> crate::cards::Colors {
    if !crate::engine::mana::paying(g).is_some_and(|c| g.db.get(c).creature) {
        return crate::cards::Colors::NONE; // the type is worked out only for a creature spell
    }
    let t = match g.perm(l).data.get(DataKey::Ctype) {
        Some(Val::Str(s)) => *s,
        _ => territory_type(g, p),
    };
    if restr_ok(g, p, Restr::CreatureType(t)) { crate::cards::Colors::ALL } else { crate::cards::Colors::NONE }
}

// ------------------------------------------------------------------ Andúril, Flame of the West
/// the equipped creature attacks: two tapped 1/1 white Spirits with flying, attacking if it's legendary (the Ring
/// makes your Ring-bearer legendary, so the Orc Army's Spirits attack once the Ring has tempted you)
fn anduril(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    let Some(host) = g.perm(src).attached else { return Ok(vec![]) };
    if g.perm(src).owner != p || !atk.contains(&host) || !on_bf_of(g, p, host) {
        return Ok(vec![]);
    }
    let leg = is_legendary(g, host);
    let name = format!("two 1/1 flying Spirits{}", if leg { ", attacking" } else { "" });
    if !trigger_window(g, p, Some(src), &name, None)? {
        return Ok(vec![]);
    }
    let spec = Tokens {
        tgh: Some(1),
        fly: true,
        color: Some(crate::cards::Colors::from_letters("W")),
        types: vec!["spirit"],
        attacking: true,
        sick: !leg,
        ..Tokens::new(2, 1)
    };
    let toks = make_tokens(g, p, spec)?;
    Ok(if leg { toks } else { vec![] }) // tapped either way; only a legendary creature's Spirits attack
}

// ------------------------------------------------------------------ Lord of the Nazgûl
/// flying; a 3/3 menace Wraith for each instant or sorcery you cast; nine or more Wraiths are 9/9 until end of turn
/// (protection from Ring-bearers is not modeled)
fn nazgul(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let o = g.perm(src).owner;
    let d = g.db.get(c);
    if caster != o || !(d.instant || d.sorcery) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "a 3/3 Wraith with menace", None)? {
        return Ok(());
    }
    let mut data = crate::state::PermData::default();
    data.set(DataKey::Kws, Val::List(vec![Val::Str("menace")]));
    let spec = Tokens {
        tgh: Some(3),
        color: Some(crate::cards::Colors::from_letters("B")),
        types: vec!["wraith"],
        data,
        ..Tokens::new(1, 3)
    };
    make_tokens(g, o, spec)?;
    let wraiths: Vec<PermId> = g
        .player(o)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && !g.perm(m).phased && has_type(g, m, "wraith"))
        .collect();
    if wraiths.len() >= 9 {
        for &m in &wraiths {
            let x = g.perm_mut(m);
            let (a, b) = x.eot_pt;
            x.eot_pt = (a + 9 - x.pow, b + 9 - x.tgh); // base 9/9 (counters and other bonuses still apply)
        }
        g.dsl_on = true;
        crate::glog!(g, "    Lord of the Nazgûl: {} Wraiths are 9/9 this turn", wraiths.len());
    }
    Ok(())
}

// ------------------------------------------------------------------ Palantír of Orthanc
/// mine._palantir_target: the opponent to put the choice to: the one closest to dying (a person picks).
fn palantir_target(g: &Game, o: PlayerId) -> Res<Option<PlayerId>> {
    let opps = crate::engine::choice::target_opps(g, o);
    if human_of(g, o).is_some() && opps.len() > 1 {
        return Ok(Some(cards::pick_player(g, o, "target", "Palantír of Orthanc: target which opponent?", &opps)?));
    }
    Ok(crate::engine::life::lowest_face(g, &opps))
}

/// mine._palantir_lets_draw: the targeted opponent's choice: true = you draw a card, false = you mill x and they lose
/// the total mana value. The AI takes the loss while it's small and hands over the card once the expected loss would
/// really hurt (a person decides).
fn palantir_lets_draw(g: &Game, q: PlayerId, o: PlayerId, x: i64) -> Res<bool> {
    if human_of(g, q).is_some() {
        return choices::yes_no(
            g,
            q,
            &format!(
                "Palantír of Orthanc: let {} draw a card? (If not, they mill {x} and you lose life equal to the total \
                 mana value of those cards.)",
                g.player(o).name
            ),
        );
    }
    let lib = &g.player(o).library;
    let avg = if lib.is_empty() {
        0.0
    } else {
        lib.iter().map(|&c| g.db.get(c).cmc as i64).sum::<i64>() as f64 / lib.len() as f64
    };
    let expect = avg * x.min(lib.len() as i64) as f64;
    let life = g.player(q).life as f64;
    Ok(expect >= life || expect > 6.0f64.max(life / 4.0))
}

/// end step: an influence counter and scry 2, then the targeted opponent lets you draw a card or takes life loss equal
/// to the mana values of the cards you mill (one per counter)
fn palantir(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = g.perm(src).owner;
    if p != o {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "influence counter, scry 2, then an opponent chooses", Some(3.0))?
        || !on_bf_of(g, o, src)
    {
        return Ok(());
    }
    let x = g.perm(src).data.int(DataKey::Influence) + 1;
    g.perm_mut(src).data.set(DataKey::Influence, Val::Int(x));
    crate::cardcode::scry(g, o, 2, false)?;
    let Some(q) = palantir_target(g, o)? else { return Ok(()) };
    if !g.player(q).alive {
        return Ok(());
    }
    if palantir_lets_draw(g, q, o, x)? {
        crate::glog!(g, "    Palantír: {} lets {} draw a card", g.player(q).name, g.player(o).name);
        draw(g, o, 1, false)?;
    } else {
        let lib = &g.player(o).library;
        let k = (x as usize).min(lib.len());
        let loss: i32 = lib[lib.len() - k..].iter().map(|&c| g.db.get(c).cmc as i32).sum();
        mill(g, o, x as usize)?;
        crate::glog!(g, "    Palantír: {} mills {k}; {} loses {loss}", g.player(o).name, g.player(q).name);
        if loss != 0 {
            lose_life(g, q, loss, Some(o), "triggers", Some(false))?; // life loss
        }
        check_state(g)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ Twinflame
/// mine.MAGECRAFT
const MAGECRAFT: [Tag; 6] = [Tag::Ping, Tag::Mystic, Tag::Spelldraw, Tag::Spelltok, Tag::Kiln, Tag::Dragoncaller];

/// mine.twinflame_value: what a hasty token copy of creature m (until the end step) is worth this turn; spells: the
/// instants and sorceries still castable after Twinflame (each triggers a magecraft copy again)
pub(crate) fn twinflame_value(g: &Game, p: PlayerId, m: PermId, post: bool, spells: Option<usize>) -> f64 {
    let x = g.perm(m);
    let Some(cd) = x.cd else { return 0.0 };
    if !g.is_creature(m) || x.phased || is_legendary(g, m) || x.owner != p {
        return 0.0;
    }
    let t = &g.db.get(cd).tags;
    let mut v = (etb_value(g, p, m) + 0.5 * x.plus.max(0) as f64).max(0.0); // the copy enters fresh
    if t.has(Tag::Rem) && t.has(Tag::Etb) {
        v += 3.0; // Venser: another bounce
    }
    if MAGECRAFT.iter().any(|&k| t.has(k)) {
        let spells = spells.unwrap_or_else(|| {
            g.player(p)
                .hand
                .iter()
                .filter(|&&c| {
                    let d = g.db.get(c);
                    (d.instant || d.sorcery) && &*d.name != "Twinflame"
                })
                .count()
        });
        let per = if t.has(Tag::Ping) { (t.int_or_0(Tag::Ping) as usize * g.opps(p).count()) as f64 } else { 1.5 };
        v += 0.5 * per * spells as f64 * if has(g, p, Tag::Veyran) { 2.0 } else { 1.0 };
    }
    if !post && !t.has(Tag::Noatk) && epow(g, m) > 0 {
        v += 0.25 * epow(g, m) as f64; // haste: attacks this turn
    }
    v
}

/// what Twinflame costs for n targets: the printed {1}{R} and strive's {2}{R} for each target beyond the first, which is a
/// cost increase (601.2f): the {2} goes in as X and the {R} in the coloured part, so `cost_of_with` applies every reducer,
/// tax and the Trinisphere minimum to the whole cost in the engine's order. One target is exactly `cost_of`
pub(crate) fn twinflame_cost(g: &Game, p: PlayerId, c: CardId, n: usize) -> (u32, String) {
    let extra = n.saturating_sub(1);
    // Tamiyo's emblem casts the spell without paying its mana cost, but strive is an additional cost and is still paid
    // (601.2f, 118.9d): the engine prices the emblem's {0} with the strive added, so the taxes, Disruptor Flute and the
    // Trinisphere minimum apply to it as to any cost
    if g.player(p).emblems.contains(&"tamiyo") && g.player(p).hand.contains(&c) {
        return crate::engine::mana::cost_of_free_with_extra(g, p, c, 2 * extra as u32, &"R".repeat(extra)).parts();
    }
    let pips = format!("{}{}", g.db.get(c).pips, "R".repeat(extra));
    crate::engine::mana::cost_of_with(g, p, c, 2 * extra as i32, &pips).parts()
}

/// the best number of Twinflame targets: (their total value, the targets)
fn twinflame_best(g: &Game, p: PlayerId, c: CardId, post: bool) -> Option<(f64, Vec<PermId>)> {
    let mana = total_mana_spell(g, p, c, false) as i64;
    let mut rest: Vec<i64> = g
        .player(p)
        .hand
        .iter()
        .filter(|&&x| x != c && (g.db.get(x).instant || g.db.get(x).sorcery))
        .map(|&x| g.db.get(x).cmc as i64)
        .collect();
    rest.sort();
    let mut best: Option<(f64, Vec<PermId>)> = None;
    for n in 1..6usize {
        // n targets: {1}{R} + {2}{R} per extra one, and what the cost pipeline adds (a spell tax)
        let (cgn, cpips) = twinflame_cost(g, p, c, n);
        let cost = cgn as i64 + cpips.chars().count() as i64;
        if !can_pay_price(g, p, c, cgn, &cpips, false) {
            break;
        }
        let (mut left, mut spells) = (mana - cost, 0usize);
        for &x in &rest {
            // the cheapest spells still castable afterwards
            if x <= left {
                left -= x;
                spells += 1;
            }
        }
        // Twinflame is red: a creature with protection from red is not a legal target
        let red = crate::cards::Colors::from_letters("R");
        let mut ranked: Vec<(f64, PermId)> = g
            .player(p)
            .perms
            .iter()
            .filter(|&&m| !protected_from(g, m, red))
            .map(|&m| (twinflame_value(g, p, m, post, Some(spells)), m))
            .collect();
        ranked.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        ranked.truncate(n);
        if ranked.len() < n || ranked[n - 1].0 < 1.5 {
            break;
        }
        let total = ranked.iter().map(|x| x.0).psum();
        if best.as_ref().is_none_or(|b| total > b.0) {
            best = Some((total, ranked.into_iter().map(|x| x.1).collect()));
        }
    }
    best
}

/// Strive: {1}{R}, plus {2}{R} for each target beyond the first. Hasty token copies of any number of your creatures,
/// exiled at the next end step. The AI copies the creatures worth copying that it can pay for, in its main phases.
pub(crate) fn twinflame(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let Some(post) = post else { return Ok(vec![]) };
    if g.active != Some(p) || !g.player(p).hand.contains(&c) || {
        let (gn, pips) = twinflame_cost(g, p, c, 1);
        !can_pay_price(g, p, c, gn, &pips, false)
    } {
        return Ok(vec![]);
    }
    let Some((total, tg)) = twinflame_best(g, p, c, post) else { return Ok(vec![]) };
    // The Ur-Dragon seat holds Twinflame while the Garth line is alive: the combo option is its only play once the line
    // is ready, and the line has nothing to hold it for once a piece is dead, the attack is lethal or p is in danger.
    // The guard is the first expression, so no other seat reaches the rest (reads, plus a check on a copy that changes
    // nothing in this game).
    // A release that the engine proved by an attack carries that opponent in the option's `arg` (bits 40 and up, seat
    // index + 1; bit 32 is `post`), so the cast, if it is chosen, knows whom the proof attacked.
    let mut target = 0i64;
    if scion_seat(g, p) {
        if ready_garth(g, p).0 {
            return Ok(vec![]);
        }
        if garth_line_alive(g, p) && Situation::new(g, p).danger < 1.0 {
            match twinflame_release(g, p, c, &tg, post) {
                None => return Ok(vec![]),
                Some(Kill::Attack(q)) => target = (q.index() as i64 + 1) << 40,
                Some(Kill::Cast) => {}
            }
        }
    }
    let k = tg.len() - 1;
    Ok(vec![Opt {
        utility: 1.0 + 0.6 * total,
        label: format!("Twinflame ({} target{})", tg.len(), if k > 0 { "s" } else { "" }),
        act: Some(Action::Plan { f: twinflame_go, arg: c.0 as i64 | (post as i64) << 32 | target }),
    }])
}

/// How the check's copy killed an opponent: by the cast alone (Terror's triggers; the attack that follows was never
/// proven, so nothing is carried), or by an all-out attack at the opponent `Attack` names (the one attacked, which is
/// not always the one who died).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kill {
    Cast,
    Attack(PlayerId),
}

/// The lethal release: the estimate finds opponents it can kill, and the engine then kills one on a copy of the game
/// (`twinflame_confirm`). Inside the look-ahead's own copies the estimate decides alone (no copy of a copy), so the
/// release carries no opponent there (`Kill::Cast`: nothing is committed).
fn twinflame_release(g: &mut Game, p: PlayerId, c: CardId, tg: &[PermId], post: bool) -> Option<Kill> {
    let qs = twinflame_lethal(g, p, tg, post);
    if qs.is_empty() {
        None
    } else if g.in_search {
        Some(Kill::Cast)
    } else {
        twinflame_confirm(g, p, c, &qs)
    }
}

/// the combats the check plays at each opponent: the engine's chump block is a random choice (about 99.97% likely
/// against a lethal attack), so one sample can miss a block the real combat makes; every one of them must kill
const CONFIRM_COMBATS: usize = 3;

/// The release's check on the engine itself. Twinflame is cast on a copy of the game that knows only what p knows
/// (`hide`), and the copy then attacks each opponent in `qs` in turn with everything, `CONFIRM_COMBATS` times on different random
/// numbers (each must kill) (`forced_attack`, the look-ahead's
/// all-out plan), the engine answering for the opponents. Every visible effect between the cast and the end of that
/// combat is played as the engine plays it, wherever its code lives: a land's defence (Kor Haven), an opponent's
/// priority in the combat steps (Opposition, Whipcorder, Ballista Squad, an animated Mishra's Factory), the cast's own
/// triggers (Painful Quandary on the caster) and the payment (a counted Dragon tapped for mana). True only if an
/// opponent alive now has left the game, and p has not, after the cast or after one of those attacks. The copy has its
/// own random numbers (named; the game's generator is not advanced), a step budget, no log and no people; nothing in
/// this game changes. Returns how it killed (`Kill`), or None when it held.
fn twinflame_confirm(g: &mut Game, p: PlayerId, c: CardId, qs: &[PlayerId]) -> Option<Kill> {
    let opps: Vec<PlayerId> = g.opps(p).collect();
    let x = g.rng.clone().next_u64(); // a copy's draw: the game's own generator stays where it is
    let mut rng = crate::rng::Rng::named(&format!("twinflame:{}:{}:{x}", g.round, p.index()));
    let mut g2 = crate::ai::search::clone(g); // no log, no audit, no people, no tape
    g2.in_search = true; // no look-ahead, block search, survey or hold statistics inside the copy
    g2.board_cap = None;
    g2.work_cap = g2.work + g.settings.search.playout_work;
    hide(&mut g2, p, &mut rng);
    g2.rng = crate::rng::Rng::from_u64(rng.next_u64());
    confirm_on(&mut g2, p, c, &opps, qs).unwrap_or(None) // cut short by its budget: held
}

fn confirm_on(g2: &mut Game, p: PlayerId, c: CardId, opps: &[PlayerId], qs: &[PlayerId]) -> Res<Option<Kill>> {
    let killed = |x: &Game| x.player(p).alive && opps.iter().any(|&q| !x.player(q).alive);
    if !g2.stack.is_empty() || !g2.trig_queue.is_empty() {
        crate::engine::stack::settle_stack(g2)?; // copied with triggers pending: settle them first (as play_on does)
    }
    if !twinflame_go(g2, p, c.0 as i64)? {
        return Ok(None); // first main phase: post = false
    }
    if !g2.stack.is_empty() || !g2.trig_queue.is_empty() {
        crate::engine::stack::settle_stack(g2)?;
    }
    if killed(&*g2) {
        return Ok(Some(Kill::Cast)); // Terror's triggers (or anything the cast set off) were enough
    }
    if g2.over || !g2.player(p).alive {
        return Ok(None); // Painful Quandary and the like
    }
    crate::engine::turn::end_step_pools(g2); // main phase 1 ends (rule 500.4)
    g2.step = crate::state::Step::Combat;
    // the later samples' own random numbers (the first plays on the copy's, as before)
    let mut seeds = crate::rng::Rng::named(&format!("twinflame:combats:{}", g2.rng.clone().next_u64()));
    'opp: for &q in qs {
        if !g2.player(q).alive {
            continue;
        }
        for k in 0..CONFIRM_COMBATS {
            let mut g3 = g2.clone();
            if k > 0 {
                g3.rng = crate::rng::Rng::from_u64(seeds.next_u64());
            }
            g3.forced_attack = Some((q, "all"));
            crate::engine::combat::combat(&mut g3, p)?;
            if !killed(&g3) {
                continue 'opp;
            }
        }
        return Ok(Some(Kill::Attack(q)));
    }
    Ok(None)
}

/// The copy hides what p can't see: each living opponent's hand goes back into its library and every library is
/// shuffled, except the cards p put on top of its own (`known_top`), as `search::determinize` does, but with no hand
/// dealt: the release reads only the visible board (FINDINGS L2). Known cards stay in the hand: a commander put there,
/// and the exiled cards the engine holds there (`values::hand_proper` leaves them out: cards it may play from exile,
/// Prosper's, cards taken from another player, Opposition Agent's; a foretold card counts as known too)
fn hide(g2: &mut Game, p: PlayerId, rng: &mut crate::rng::Rng) {
    let known = crate::engine::tutors::seen_top(g2, p);
    let secret: Vec<Vec<CardId>> = g2.players.iter().map(|q| crate::engine::values::hand_proper(g2, q.id)).collect();
    for (q, secret) in g2.players.iter_mut().zip(&secret) {
        if q.id == p {
            let n = q.library.len().saturating_sub(known);
            rng.shuffle(&mut q.library[..n]);
        } else if q.alive {
            let (cmd, cmd2) = (q.cmd, q.cmd2);
            let (back, keep): (Vec<CardId>, Vec<CardId>) =
                q.hand.iter().copied().partition(|&x| x != cmd && Some(x) != cmd2 && secret.contains(&x));
            q.hand = keep;
            q.library.extend(back);
            rng.shuffle(&mut q.library);
        }
    }
}

/// Can p's attack and Twinflame's copies still take life from `q`? One term for every gate the engine applies between
/// "damage is dealt" and "the opponent is eliminated", read without writing. `lose_life`: a locked life total; protection,
/// The One Ring, Glacial Chasm and the like through `prevents_damage`; Gisela's halving; Pariah's redirection to a
/// creature; Serra's emblem floor; Phyrexian Unlife's poison instead of life loss at 0 or less life; Angel's Grace's
/// floor of 1. `check_state`: Unlife, Herald of Eternal Dawn and Angel's Grace keep a player at 0 or less life in the
/// game. Doublers (Fiery Emancipation, Lightning's stagger, Bloodletter) only make the true damage larger, so they are
/// not read.
fn clean(g: &Game, p: PlayerId, q: PlayerId) -> bool {
    let pl = g.player(q);
    let mut floor = i32::MAX; // Serra's emblem with a creature: damage can't take q below 1, which lowers `floor`
    crate::impls::alela::serra_floor(g, q, &mut floor);
    pl.alive
        && !pl.life_locked
        && !prevents_damage(g, q, Some(p))
        && crate::impls::t3_aurelia::gisela_scale(g, q, 100) >= 100
        && floor == i32::MAX
        && !crate::impls::t6_stax::grace_active(g, q)
        && !crate::impls::tymna_cards::unlife(g, q)
        && !crate::impls::t0_giada::cant_lose(g, q)
        && !pl.perms.iter().any(|&m| g.perm(m).on_bf && g.perm(m).name == "Pariah")
}

/// Terror of the Peaks' triggers (one per entry in `triggers`, the power of each) as `t2::best_target_any` resolves them,
/// replayed on local life totals: the first opponent whose life is the trigger's power or less takes it; else a creature
/// the engine would remove (an opponent's targetable creature with toughness within the power and `pval` 3 or more);
/// else the opponent with the highest `threat`, which is the permanents' worth plus `0.05 * (life - start life)` and so follows
/// the local life. Returns what each opponent takes. The replay stops, with what it has counted so far, at the first
/// trigger whose outcome it can't follow: one that removes a creature, or one aimed at an opponent whose damage is
/// reduced rather than prevented (`clean` is false while the opponent can be hit). An opponent that nothing can damage
/// (protection, a locked life total) keeps its life and so keeps being the aim, exactly as in the engine.
fn terror_replay(g: &Game, p: PlayerId, triggers: &[i32]) -> Vec<(PlayerId, i64)> {
    let opps = crate::engine::choice::target_opps(g, p);
    if opps.is_empty() {
        return vec![]; // nobody to aim at (`best_target_any` returns early too)
    }
    let mut life: Vec<i64> = opps.iter().map(|&o| g.player(o).life as i64).collect();
    let mut taken = vec![0i64; opps.len()];
    // the permanents' worth, from which the engine's `threat` differs by 0.05 * (life - start life)
    let worth: Vec<f64> = opps
        .iter()
        .map(|&o| g.player(o).perms.iter().filter(|&&m| !g.perm(m).phased).map(|&m| pval(g, m)).psum())
        .collect();
    for &n in triggers {
        let n64 = n as i64;
        let i = if let Some(i) = life.iter().position(|&l| l <= n64) {
            i
        } else {
            let removable = g
                .opps(p)
                .flat_map(|o| g.player(o).perms.iter().copied())
                .filter(|&m| g.is_creature(m) && !untargetable(g, m) && etgh(g, m) <= n)
                .collect::<Vec<PermId>>();
            if max_by(&removable, |m| pval(g, m)).is_some_and(|b| pval(g, b) >= 3.0) {
                break; // a creature goes: its worth leaves the aim, which the replay doesn't follow
            }
            let idx: Vec<usize> = (0..opps.len()).collect();
            max_by(&idx, |i| worth[i] + (life[i] as f64 - g.player(opps[i]).start_life as f64) * 0.05).unwrap()
        };
        let o = opps[i];
        if g.player(o).life_locked || prevents_damage(g, o, Some(p)) {
            continue; // nothing happens to it: same life, same aim next time
        }
        if !clean(g, p, o) {
            break; // halved, floored, redirected or turned into poison: not followed
        }
        life[i] -= n64;
        taken[i] += n64;
    }
    opps.into_iter().zip(taken).collect()
}

/// m can't be blocked except by a flier or a reach creature, as `combat::can_block` reads it: the flying keyword in the
/// ability language, the permanent's flying flag unless an Equipment took the keyword away (Colossus Hammer), or flying
/// until end of turn
fn flies_over(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    (g.dsl_on && kw(g, m, "flying"))
        || (x.fly && !crate::impls::cloud::loses_flying(g, m))
        || x.eot_kw.contains(&"flying")
}

/// A visible opponent effect that fires while the line plays out and that the estimate does not follow: a compiled
/// trigger on Twinflame's cast ("whenever an opponent casts": Sunscorch Regent's life, Arasta's reach Spider), on a copy
/// entering ("whenever a creature [an opponent controls] enters": Soul Warden, Soul's Attendant, Auriok Champion,
/// Authority of the Consuls, Suture Priest; none while creatures entering trigger nothing) or on the attack ("whenever a
/// player attacks": Aurelia, the Law Above), or card code on a life loss (Exquisite Blood, Bloodthirsty Conqueror), on
/// any creature entering that untaps blockers (an Intruder Alarm with its abilities, whoever controls it) or at the
/// beginning of combat that taps or untaps creatures (Koma, Cosmos Serpent and Sting, the Glinting Dagger of an
/// opponent). `dsl::fire` reads phasing but not lost abilities, so neither does this. Any of them holds the release.
fn foreign_triggers(g: &Game, p: PlayerId, quiet: bool) -> bool {
    use crate::dsl::model::Ability;
    let compiled = crate::dsl::active(g)
        && g.opps(p).any(|q| {
            g.player(q).perms.iter().copied().chain(crate::dsl::land_sources(g, q)).any(|s| {
                let x = g.perm(s);
                !x.phased
                    && x.cd.is_some_and(|cd| {
                        g.db.get(cd).abilities.iter().any(|a| match a {
                            Ability::Triggered { event, source, who, .. } => match event.as_str() {
                                "etb" => !quiet && matches!(source.as_deref(), Some("opp_creature" | "any_creature")),
                                "cast" => who.as_deref() != Some("you"),
                                "attack" => source.as_deref() == Some("any_player"),
                                _ => false,
                            },
                            _ => false,
                        })
                    })
            })
        });
    let hooks = crate::engine::hooks::hooked;
    compiled
        || hooks(g, Event::LoseLife).iter().any(|(s, _)| g.perm(*s).owner != p)
        || (!quiet && hooks(g, Event::Etb).iter().any(|(s, _)| g.perm(*s).name == "Intruder Alarm"))
        || hooks(g, Event::EachCombat).iter().any(|(s, _)| {
            g.perm(*s).owner != p && matches!(g.perm(*s).name, "Koma, Cosmos Serpent" | "Sting, the Glinting Dagger")
        })
}

/// Twinflame's copies and p's ready fliers kill one opponent this turn: first main phase, and an opponent whom nothing
/// protects (The One Ring and the like prevent all of it). Two kinds of damage reach that opponent:
/// - combat damage, if it has no untapped flier or reach creature to block: p's ready fliers and the flying copies,
///   unless an attack cap is out anywhere (Angelic Arbiter, Sandwurm Convergence, Crawlspace, Silent Arbiter: some turn
///   on only with the cast) or q's attacks are taxed (Ghostly Prison, Propaganda: the mana left may be restricted, wasted
///   by the end of the phase or spent first, and the AI keeps none back). Those states count no combat damage. A
///   creature locked by an Arrest-style Aura can't attack;
/// - Terror of the Peaks' enter trigger (not combat, so a blocker doesn't stop it, but it targets: a hexproof player
///   can't be hit): each Terror p controls deals the power of every copy that enters, aimed trigger by trigger as the
///   engine does (`terror_replay`).
/// The opponent must be `clean`: nothing may halve, floor, redirect or prevent the damage, or keep the opponent in the
/// game at 0 or less life; a fog this turn or a prevented attacker removes combat damage.
/// The copies are what the resolution really makes: the printed power of each target that Twinflame can legally target
/// (no protection from red), `repl::tokens` of them per target (Doubling Season and company), while the token cap
/// leaves room. Blocks by ground creatures are ignored: everything that deals combat damage here flies.
/// Returns the opponents it finds killable (none: no release).
fn twinflame_lethal(g: &Game, p: PlayerId, tg: &[PermId], post: bool) -> Vec<PlayerId> {
    twinflame_reach(g, p, tg, post)
        .into_iter()
        .filter(|&(q, dmg)| dmg >= g.player(q).life as i64)
        .map(|x| x.0)
        .collect()
}

/// The estimate behind `twinflame_lethal`: the damage it counts to each opponent it can count on (a `clean` one), in
/// seat order; empty in the cases where it counts nothing (`post`, a foreign trigger). `twinflame_lethal` keeps those
/// whose damage reaches their life; the committed attack's re-check also reads the margin (damage minus life).
fn twinflame_reach(g: &Game, p: PlayerId, tg: &[PermId], post: bool) -> Vec<(PlayerId, i64)> {
    if post {
        return vec![];
    }
    let red = crate::cards::Colors::from_letters("R");
    let pacify = !g.auras.is_empty();
    // the flying power p can attack with: its ready fliers and the flying copies
    let mut fliers: i32 = g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| {
            let x = g.perm(m);
            g.is_creature(m)
                && x.on_bf
                && !x.phased
                && !x.tapped
                && !x.noatk
                && (!x.sick || has_haste(g, m))
                && epow(g, m) > 0
                && flies_over(g, m)
                && !kw(g, m, "infect") // infect damage is poison, not life loss
                && x.name != "Szadek, Lord of Secrets" // its combat damage becomes counters and a mill
                && !repl::source_prevented(g, m)
                && !repl::dovin(g, m)
                && !(pacify && crate::cardcode::locked(g, m, "pacify"))
        })
        .map(|&m| epow(g, m))
        .ssum();
    let n = repl::creature_tokens(g, p, 1);
    let mut room = TOKEN_CAP.saturating_sub(g.player(p).perms.iter().filter(|&&m| g.perm(m).token).count()) as u32;
    // the copies' powers with how many of each enter (one trigger of each Terror per copy)
    let mut copies: Vec<(i32, u32)> = vec![];
    for &m in tg {
        let Some(cd) = g.perm(m).cd.filter(|_| !protected_from(g, m, red)) else { continue };
        let made = n.min(room);
        room -= made;
        let d = g.db.get(cd);
        if made > 0 && d.pow > 0 {
            copies.push((d.pow, made));
            // a copy that enters tapped (Blind Obedience, Authority of the Consuls, Thalia) can't attack; its entry still
            // triggers Terror. The target stands in for the token: the same controller and a creature
            if d.has_kw("flying")
                && !d.has_kw("infect")
                && &*d.name != "Szadek, Lord of Secrets"
                && !repl::enters_tapped(g, p, Some(m))
            {
                fliers = fliers.saturating_add(d.pow.saturating_mul(made.min(i32::MAX as u32) as i32));
            }
        }
    }
    if chasm(g, p) {
        fliers = 0; // Glacial Chasm: creatures you control can't attack
    }
    // an attack cap anywhere (Arbiter, Sandwurm Convergence, Crawlspace, Silent Arbiter, Mirri): not modelled, see below
    let capped = !crate::engine::hooks::hooked(g, Event::AttackCap).is_empty();
    // Hushbringer (and `skip_etb`) stop a creature's enter triggers from running at all, Terror's included
    let quiet = g.skip_etb || repl::hushed(g);
    if foreign_triggers(g, p, quiet) {
        return vec![];
    }
    // a Terror whose abilities are lost (`neutered`) has no trigger, as in `hooks::hooked`
    let terrors = if quiet {
        0
    } else {
        g.player(p)
            .perms
            .iter()
            .filter(|&&m| {
                g.perm(m).on_bf
                    && !g.perm(m).phased
                    && !g.perm(m).neutered
                    && g.perm(m).name == "Terror of the Peaks"
                    && !repl::source_prevented(g, m)
            })
            .count() as u32
    };
    // a fog this turn (Spore Frog and the like, Arachnogenesis, Galadhrim Ambush): all combat damage, or all of it by
    // creatures that aren't Spiders or Elves, is prevented
    let st = g.turn_stamp();
    let fogged = g.fog == Some(st)
        || g.fog_spiders == Some(st)
        || g.players.iter().any(|o| o.flag_turn.get(&"elf_fog") == Some(&st));
    // one trigger of every Terror per copy that enters, each of the copy's power
    let mut triggers: Vec<i32> = vec![];
    if terrors > 0 {
        for &(pow, made) in &copies {
            let k = (made as usize).saturating_mul(terrors as usize).min(1 << 20);
            triggers.extend(std::iter::repeat_n(pow, k));
        }
    }
    let taken = terror_replay(g, p, &triggers);
    g.opps(p)
        .filter_map(|q| {
            if !clean(g, p, q) {
                return None;
            }
            let blocked_in_the_air = g.player(q).perms.iter().any(|&b| {
                let x = g.perm(b);
                g.is_creature(b)
                    && x.on_bf
                    && !x.phased
                    && !x.tapped
                    && (x.fly
                        || kw(g, b, "flying")
                        || kw(g, b, "reach")
                        || x.cd.is_some_and(|cd| g.db.get(cd).tag(Tag::Reach)))
            });
            // attack restrictions are not modelled: a cap (Arbiter, Sandwurm, Crawlspace ...) can turn on with the cast and a tax
            // is paid from mana that may be restricted, wasted by the end of the phase or spent first, so any of them means no
            // combat damage is counted
            let taxed = attack_restrictions(g, p, q).0 > 0
                || crate::engine::hooks::hooked(g, Event::AttackTax).iter().any(|(s, _)| g.perm(*s).owner == q);
            // Serra's Emissary (protection from creatures) and Heroic Sacrifice stop combat damage only
            let shielded = crate::impls::t12_kaalia_sythis::emissary_shields(g, q)
                || g.t0c.sac.is_some_and(|(o, _, at)| o == q && at == st);
            // q's visible blocking and defending effects (Spore Frog, Mirage Mirror, Yawgmoth, Brimaz) act once the attackers
            // are declared: each handler returns unless its controller is the defender. An ordinary land (Kor Haven) is
            // never in `hooked`; the engine check plays it
            let guarded = [Event::Blocks, Event::Defend, Event::LandDefend]
                .iter()
                .any(|&e| crate::engine::hooks::hooked(g, e).iter().any(|(s, _)| g.perm(*s).owner == q));
            let combat =
                if blocked_in_the_air || capped || taxed || fogged || shielded || guarded { 0 } else { fliers };
            // Terror's triggers do not depend on blockers; a hexproof player can't be targeted, whatever the engine's aim
            let hit = if !crate::engine::values::may_target_player(g, p, q, crate::cards::Colors::from_letters("R")) {
                0
            } else {
                taken.iter().find(|x| x.0 == q).map_or(0, |x| x.1)
            };
            Some((q, combat as i64 + hit))
        })
        .collect()
}

fn twinflame_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (c, post) = (CardId(arg as u16), (arg >> 32) & 1 != 0);
    // the opponent the release's check proved (seat index + 1 in bits 40 and up): none for any other cast
    let proven = (arg >> 40 > 0).then(|| PlayerId((arg >> 40) as u8 - 1));
    // the targets as the option chose them (Python's closure keeps them; nothing has happened since)
    let Some((_, tg)) = twinflame_best(g, p, c, post) else { return Ok(false) };
    let targets: Vec<PermId> = tg.into_iter().filter(|&m| on_bf_of(g, p, m) && !g.perm(m).phased).collect();
    if !g.player(p).hand.contains(&c) || targets.is_empty() {
        return Ok(false);
    }
    let (gn, pips) = twinflame_cost(g, p, c, targets.len());
    if !can_pay_price(g, p, c, gn, &pips, false) {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    if !pay_price(g, p, c, gn, &pips, false)? {
        g.player_mut(p).hand.push(c); // unpaid: the card stays in hand
        return Ok(false);
    }
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    if g.log.is_some() {
        let names: Vec<&str> = targets.iter().map(|&m| g.perm(m).name).collect();
        crate::glog!(g, "  {} casts Twinflame copying {}", g.player(p).name, names.join(", "));
    }
    let aimed = Ctx { perms: targets.clone(), ..Ctx::default() };
    let Some((who, now)) = cast_window(g, p, c, "hand", aimed, 3.0, vec![])? else { return Ok(true) };
    if who != p {
        // taken: the new controller's targets; those still not creatures they control get nothing
        let mut own = now.perms;
        own.retain(|m| g.player(who).perms.contains(m) && g.is_creature(*m) && !g.perm(*m).phased);
        for m in own {
            for _ in 0..repl::tokens(g, who, 1).min(TOKEN_CAP as u32) {
                let Some(cp) = crate::engine::zones::enter_copy_of(g, who, m, None)? else { break };
                g.perm_mut(cp).sick = false;
                g.perm_mut(cp).temp = true;
            }
        }
        g.player_mut(p).gy.push(c);
        check_state(g)?;
        return Ok(true);
    }
    let mut made = 0u32;
    // a target that left the battlefield (or phased out) during the cast: the margin is no reference (this includes a
    // loss the check's copy also had, such as Kaervek's trigger: a conservative drop); the token cap and room limit are
    // not flagged, the check met the same ones
    let mut changed = false;
    for m in targets {
        // phased out: the loop still copies it; flagged conservatively
        if !on_bf_of(g, p, m) || g.perm(m).phased {
            changed = true;
        }
        if !on_bf_of(g, p, m) {
            continue;
        }
        // Doubling Season and company: `repl::tokens` copies of each target, while the token cap leaves room
        for _ in 0..repl::creature_tokens(g, p, 1).min(TOKEN_CAP as u32) {
            let Some(cp) = crate::engine::zones::enter_copy_of(g, p, m, None)? else { break };
            g.perm_mut(cp).sick = false; // haste; exiled at the end step
            g.perm_mut(cp).temp = true;
            made += 1;
        }
    }
    g.player_mut(p).gy.push(c);
    check_state(g)?;
    // The release's proof was an all-out attack at `proven`: this turn's first combat takes it (`release_plan`). Only
    // the real game's AI seat commits, after copies entered and p is still in the game; a look-ahead copy keeps the
    // heuristic attack (FINDINGS L9).
    if scion_seat(g, p) && made > 0 && !g.in_search && !crate::human::is_human(g, p) && g.player(p).alive && !g.over {
        if let Some(q) = proven {
            // the estimate's margin on what is out now (Terror's triggers already dealt, the copies counted as ready
            // fliers); `i64::MAX` when it does not count q, or when a target left during the cast: the re-check then
            // asks for lethal
            let margin = twinflame_reach(g, p, &[], false)
                .into_iter()
                .find(|x| x.0 == q && !changed)
                .map_or(i64::MAX, |(_, dmg)| dmg - g.player(q).life as i64);
            g.release_attack = Some((p, g.player(p).turns, q, margin));
        }
    }
    Ok(true)
}

/// The first combat's plan after a Twinflame release: all at the opponent the check proved, if it still holds on the
/// real board. The plan is keyed to the seat and its turn count (an extra turn in the same round is another turn) and
/// is used once. It is checked again with the estimate on what is out now (`twinflame_reach` with no new targets: the
/// copies that entered count as ready fliers and Terror's triggers already happened): main phase 1 goes on after the
/// cast, and opponents can answer before combat (life gained, copies removed, a counted Dragon tapped for mana). The
/// estimate may undercount the proven attack (double strike, a damage doubler), so the plan is kept when the estimate
/// still finds q killable, or is no worse than it was when the copies entered (`m1 >= m0`, the margin stored with the
/// plan); it only ever drops a plan. The margin starts once the copies have entered: a target that left the battlefield
/// during the cast is caught (the margin is then `i64::MAX`, so the plan needs lethal now); life gained in response, or
/// fewer copies per target (Doubling Season removed in response), is not, when the estimate is already below lethal
/// after the cast. AI opponents answer a spell only with counters and the stack responses, and their cast triggers
/// (Kaervek the Merciless's, which the check plays as well; the flag still drops the plan there when the estimate is
/// below lethal) are played in the check, so the uncaught cases concern a person's seat in practice mode. If it is
/// dropped, the combat chooses as it always did.
pub(crate) fn release_plan(g: &mut Game, p: PlayerId) -> Option<(PlayerId, Sym)> {
    if !scion_seat(g, p) {
        return None;
    }
    let (a, turns, q, m0) = g.release_attack.take()?;
    if a != p || turns != g.player(p).turns || !g.player(q).alive || !g.opps(p).any(|o| o == q) {
        return None;
    }
    let m1 = twinflame_reach(g, p, &[], false)
        .into_iter()
        .find(|x| x.0 == q)
        .map(|(_, dmg)| dmg - g.player(q).life as i64)?;
    if m1 < 0 && m1 < m0 {
        return None;
    }
    crate::glog!(g, "      [{} attack plan by Twinflame release: all at {}]", g.player(p).name, g.player(q).name);
    Some((q, "all"))
}

// ------------------------------------------------------------------ Galvanic Iteration, Fiery Emancipation
/// copies your next instant or sorcery this turn (a copy: magecraft fires again); flashback {1}{U}{R}
fn galvanic(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    g.player_mut(p).galvanic = Some(g.turn_stamp());
    crate::glog!(g, "    Galvanic Iteration: {}'s next instant or sorcery this turn is copied", g.player(p).name);
    Ok("gy") // (Python: 'exile' with ctx['flashback'], which nothing sets; flashback casts are exiled anyway)
}

/// damage your sources deal to opponents and their permanents is tripled (pings, burn, combat): the engine reads it
/// by name; this hook only puts it among the hooked permanents, as Python's does
fn emancipation_live(_g: &mut Game, _src: Src, _p: PlayerId, _m: PermId) -> Res {
    Ok(())
}

// ------------------------------------------------------------------ Docent of Perfection // Final Iteration
pub const DOCENT: &str = "Docent of Perfection // Final Iteration";

fn wizards(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.is_creature(m) && !g.perm(m).phased && has_type(g, m, "wizard")).count()
}

fn docent_in(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        g.selfpt = true; // the engine reads its Wizards' size from here on
    }
    Ok(())
}

/// mine._final: transformed: once its controller has had three Wizards (its trigger's 'then if you control three or
/// more Wizards, transform'; kept once true). Python marks it whenever the Wizards' size or flying is read; reads
/// can't write here, so a read also counts three Wizards now, and the state check (docent_latch) keeps it.
fn is_final(g: &Game, src: PermId) -> bool {
    let x = g.perm(src);
    x.data.truthy(DataKey::Final) || (x.on_bf && wizards(g, x.owner) >= 3)
}

/// the state check that keeps Final Iteration transformed once it has had three Wizards
fn docent_latch(g: &mut Game, src: Src) -> Res {
    if !g.perm(src).data.truthy(DataKey::Final) && is_final(g, src) {
        g.perm_mut(src).data.set(DataKey::Final, Val::Bool(true));
        crate::glog!(g, "    Docent of Perfection transforms into Final Iteration");
    }
    Ok(())
}

/// mine._final_iteration (common.CREATURE_PT): Wizards you control get +2/+1 per transformed Docent
fn final_iteration(g: &Game, m: PermId) -> (i32, i32) {
    let p = g.perm(m).owner;
    if !g.is_creature(m) || !has_type(g, m, "wizard") {
        return (0, 0);
    }
    let k = g
        .player(p)
        .perms
        .iter()
        .filter(|&&x| card_name(g, x) == Some(DOCENT) && !g.perm(x).phased && is_final(g, x))
        .count() as i32;
    (2 * k, k)
}

/// a 1/1 Human Wizard per instant or sorcery you cast; with three Wizards it transforms into Final Iteration: Wizards
/// you control get +2/+1 and have flying
fn final_fly(g: &Game, src: Src, m: PermId, kw: Sym) -> bool {
    kw == "flying"
        && g.perm(m).owner == g.perm(src).owner
        && g.is_creature(m)
        && has_type(g, m, "wizard")
        && is_final(g, src)
}

// ------------------------------------------------------------------ Manamorphose
/// add two mana in any combination of colours, draw a card (a person's pool gets it).
fn manamorphose(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    if human_of(g, p).is_some() {
        g.player_mut(p).pool.add('A', 2);
    } else {
        g.player_mut(p).mana.add(Kind::Any, 2);
    }
    draw(g, p, 1, false)?;
    Ok("gy")
}

// ======================================================== Sephiroth's loops
// Each loop is run as its end result, after one window for opponents to answer a key piece (ais.combo_interrupted).
/// mine.OUTLETS: free sacrifice outlets
pub const OUTLETS: [&str; 3] = ["Viscera Seer", "Ashnod's Altar", "Altar of Dementia"];
/// mine.DRAINS
const DRAINS: [&str; 2] = ["Blood Artist", "Zulaport Cutthroat"];
const MIKAEUS: &str = "Mikaeus, the Unhallowed";
const MELIRA: &str = "Melira, Sylvok Outcast";

/// a loop: its name, piece groups (one card of each), and whether it kills alone (else it needs a payoff)
pub struct Loop {
    pub name: &'static str,
    pub groups: &'static [&'static [&'static str]],
    pub kills: bool,
}

/// mine.LOOPS
pub const LOOPS: [Loop; 5] = [
    // outlet: trisk_needs_outlet
    Loop { name: "Mikaeus + Triskelion", groups: &[&[MIKAEUS], &["Triskelion"]], kills: true },
    Loop { name: "Mikaeus + Kitchen Finks", groups: &[&[MIKAEUS], &["Kitchen Finks"], &OUTLETS], kills: false },
    Loop { name: "Melira + Kitchen Finks", groups: &[&[MELIRA], &["Kitchen Finks"], &OUTLETS], kills: false },
    Loop {
        name: "Nim Deathmantle + Ashnod's Altar + Grave Titan",
        groups: &[&["Nim Deathmantle"], &["Ashnod's Altar"], &["Grave Titan"]],
        kills: false,
    },
    // sacrifice Priest to the Altar (CC), Deathmantle returns it for 4, it adds BBB: one more mana and one more death a
    // turn of the loop (a drain on the battlefield kills; otherwise infinite mana)
    Loop {
        name: "Nim Deathmantle + Ashnod's Altar + Priest of Gix",
        groups: &[&["Nim Deathmantle"], &["Ashnod's Altar"], &["Priest of Gix"]],
        kills: false,
    },
];

/// mine.LOOP_CARDS: every piece of a loop
pub fn loop_card(name: &str) -> bool {
    LOOPS.iter().any(|l| l.groups.iter().any(|grp| grp.contains(&name)))
}

/// mine.trisk_needs_outlet: Mikaeus + Triskelion needs no outlet: returned by undying with four counters, Triskelion
/// pings itself twice and opponents twice, and dies as a 2/2 with 2 damage. Only a counterless toughness of 4 or more
/// (Elesh Norn, Grand Cenobite, or Nim Deathmantle on it) makes it ping itself four times; then it takes a free
/// sacrifice outlet
fn trisk_needs_outlet(g: &Game, p: PlayerId, names: &[&str]) -> bool {
    let t = g.player(p).perms.iter().copied().find(|&m| card_name(g, m) == Some("Triskelion") && !g.perm(m).phased);
    // under Eldrazi Monument a counterless Triskelion is indestructible: it never dies to its own pings, so the loop needs
    // a free outlet to kill it (a sacrifice ignores indestructible)
    let mon = super::marchesa::monument_live(g, p);
    match t {
        Some(t) => etgh(g, t) - g.perm(t).plus >= 4 || (mon && crate::engine::values::indestructible(g, t)),
        None => names.contains(&"Elesh Norn, Grand Cenobite") || mon,
    }
}

/// mine.loop_groups: a loop's piece groups as they stand: Mikaeus + Triskelion adds an outlet only when it needs one
fn loop_groups(g: &Game, p: PlayerId, l: &Loop, names: &[&str]) -> Vec<&'static [&'static str]> {
    let mut v = l.groups.to_vec();
    if l.name == LOOPS[0].name && trisk_needs_outlet(g, p, names) {
        v.push(&OUTLETS);
    }
    v
}

/// mine._names_bf: the names of p's permanents whose abilities work
fn names_bf(g: &Game, p: PlayerId) -> Vec<&str> {
    let mut out: Vec<&str> = vec![];
    for &m in &g.player(p).perms {
        let x = g.perm(m);
        let Some(n) = card_name(g, m) else { continue };
        if !x.phased && !x.neutered && !stopped(g, n) && piece_works(g, p, m, n) && !out.contains(&n) {
            out.push(n);
        }
    }
    out
}

/// the piece's ability that the loops use can be activated (the Altar's mana, the outlets, Triskelion's ping)
fn piece_works(g: &Game, p: PlayerId, m: PermId, name: &str) -> bool {
    use crate::impls::line_check as check;
    match name {
        "Ashnod's Altar" => check::mana_works(g, p, m),
        "Viscera Seer" | "Altar of Dementia" | "Triskelion" => check::works(g, p, m),
        _ => true,
    }
}

/// the loop brings its creature back with an enters trigger it needs (Grave Titan's Zombies, Priest of Gix's mana,
/// Kitchen Finks' life when that is all the loop is for)
fn loop_enters(name: &str) -> bool {
    name.ends_with("Grave Titan") || name.ends_with("Priest of Gix")
}

/// whom loop i takes out, as it stands: the death drains, Triskelion's pings, and Altar of Dementia's mill
pub(crate) fn loop_takes(g: &Game, p: PlayerId, i: usize) -> Takes {
    use crate::impls::line_check as check;
    let names = names_bf(g, p);
    if !loop_kills(LOOPS[i].name, &names) {
        return Takes::none();
    }
    // Solemnity: Triskelion comes back without counters and dies with nothing to ping with
    let pings = (i == 0 || LOOPS[i].name.starts_with("Nim") && names.contains(&"Triskelion")) && !repl::solemnity(g);
    let mut takes = check::death_takes(g, p, false);
    if pings {
        takes = takes.and(check::pinged(g, p));
    }
    if names.contains(&"Altar of Dementia") {
        let milled = check::milled(g, p);
        if milled.full(g, p) {
            return milled;
        }
        takes = takes.and(milled);
    }
    takes
}

/// mine.loop_kills: does this loop win with what is on the battlefield (names)?
fn loop_kills(name: &str, names: &[&str]) -> bool {
    if LOOPS.iter().find(|l| l.name == name).is_some_and(|l| l.kills) {
        return true;
    }
    if DRAINS.iter().any(|d| names.contains(d)) || names.contains(&"Altar of Dementia") {
        return true; // drain, or mill everyone
    }
    name.starts_with("Nim") && names.contains(&"Triskelion") // infinite mana: Deathmantle keeps returning Triskelion
}

/// mine.loops_blocked: graveyard hate, Hushbringer or Containment Priest: nothing that dies comes back, or its triggers
/// don't happen
pub(crate) fn loops_blocked(g: &Game, p: PlayerId) -> bool {
    repl::no_graveyard(g, p) || repl::hushed(g) || repl::contained(g)
}

/// mine.seph_loops: the loops p can run now: (loop index, key permanents, kills)
pub fn seph_loops(g: &Game, p: PlayerId) -> Vec<(usize, Vec<PermId>, bool)> {
    if g.player(p).key != "seph" {
        return vec![];
    }
    loops_now(g, p)
}

/// the loops any deck can run now (the combo catalogue entry in impls/mikaeus_trisk.rs): (loop index, key
/// permanents, kills)
pub fn loops_now(g: &Game, p: PlayerId) -> Vec<(usize, Vec<PermId>, bool)> {
    if loops_blocked(g, p) {
        return vec![];
    }
    let names = names_bf(g, p);
    let mut out = vec![];
    for (i, l) in LOOPS.iter().enumerate() {
        let groups = loop_groups(g, p, l, &names);
        if !groups.iter().all(|grp| grp.iter().any(|n| names.contains(n))) {
            continue;
        }
        if loop_enters(l.name) && !crate::impls::line_check::enters_work(g, p, true) || i == 0 && repl::solemnity(g) {
            continue;
        }
        let mut keys = vec![];
        for (gi, grp) in groups.iter().enumerate() {
            // a piece is key only if nothing else fills its role
            let have: Vec<PermId> = g
                .player(p)
                .perms
                .iter()
                .copied()
                .filter(|&m| card_name(g, m).is_some_and(|n| grp.contains(&n)) && !g.perm(m).phased)
                .collect();
            let both = names.contains(&MIKAEUS) && names.contains(&MELIRA);
            if have.len() == 1 && !(gi == 0 && l.name.ends_with("Kitchen Finks") && both) {
                keys.push(have[0]);
            }
        }
        out.push((i, keys, loop_kills(l.name, &names)));
    }
    out
}

/// mine.run_loop
pub fn run_loop(g: &mut Game, p: PlayerId, i: usize, keys: &[PermId], kills: bool) -> Res<bool> {
    let name = LOOPS[i].name;
    let turns = g.player(p).turns;
    let pl = g.player_mut(p);
    pl.stat("combo_attempt", 1);
    pl.milestone.entry("combo").or_insert(turns);
    pl.loop_turn = Some(turns);
    crate::glog!(g, "  {} goes for the {name} loop", g.player(p).name);
    if crate::ai::combo_interrupted(g, p, "seph", keys)? {
        g.player_mut(p).stat("combo_stopped", 1);
        crate::glog!(g, "    ...the loop is stopped");
        return Ok(true);
    }
    if has_shards(g, p) && i != 0 {
        for q in g.opps(p).collect::<Vec<_>>() {
            // Aura Shards: every creature entering destroys one
            for m in g.player(q).perms.clone() {
                let ae = crate::engine::values::ptypes(g, m).has(Types::union(Types::ARTIFACT, Types::ENCHANTMENT));
                if ae && !indestructible(g, m) && !untargetable(g, m) {
                    die(g, m, "destroy")?;
                }
            }
        }
        crate::glog!(g, "    Aura Shards clears the opponents' artifacts and enchantments");
    }
    if kills {
        let takes = loop_takes(g, p, i);
        crate::ai::win_over(g, p, &takes, "combo")?;
        return Ok(true);
    }
    if name.contains("Finks") {
        crate::engine::life::gain(g, p, 1000)?;
        crate::glog!(g, "    {} gains 1000 life (as good as infinite)", g.player(p).name);
    } else if name.ends_with("Priest of Gix") {
        // infinite black mana (BBB back each loop, net one more than it cost), no Zombies
        g.player_mut(p).mana.add(Kind::B, 20);
        crate::glog!(g, "    {} floats 20 black mana", g.player(p).name);
    } else {
        // infinite colourless mana, a Zombie kept each loop
        let spec = Tokens { color: Some(crate::cards::Colors::from_letters("B")), ..Tokens::new(20, 2) };
        make_tokens(g, p, spec)?;
        g.player_mut(p).mana.add(Kind::C, 20);
        crate::glog!(g, "    {} keeps 20 Zombies and floats 20 colourless mana", g.player(p).name);
    }
    Ok(true)
}

fn has_shards(g: &Game, p: PlayerId) -> bool {
    g.player(p).perms.iter().any(|&m| card_tag(g, m, Tag::Shards) && !g.perm(m).phased)
}

/// Kitchen Finks' enters trigger gains p life
fn loop_gains(g: &Game, p: PlayerId) -> bool {
    use crate::impls::line_check as check;
    check::enters_work(g, p, true) && check::can_gain(g, p)
}

/// mine.loop_options: the AI's main-phase options for Sephiroth's loops
pub fn loop_options(g: &Game, p: PlayerId) -> Vec<Opt> {
    if g.player(p).loop_turn == Some(g.player(p).turns) {
        return vec![];
    }
    let mut o = vec![];
    for (i, _, kills) in seph_loops(g, p) {
        let name = LOOPS[i].name;
        if !kills && name.contains("Finks") && (g.player(p).life >= 500 || !loop_gains(g, p)) {
            continue; // infinite life already, or none to be had
        }
        let takes = loop_takes(g, p, i);
        if kills && takes.is_empty() {
            continue;
        }
        let u = if kills {
            let value = if takes.full(g, p) { 14.0 } else { 12.0 };
            value - 6.0 * crate::ai::brain::removal_risk(g, p)
        } else if name.contains("Finks") {
            4.0
        } else {
            3.0
        };
        o.push(Opt {
            utility: u,
            label: format!("loop: {name}{}", if kills { "" } else { " (no payoff)" }),
            act: Some(Action::Plan { f: loop_go, arg: i as i64 }),
        });
    }
    o
}

fn loop_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    // the loop as the option listed it (nothing has happened since)
    let Some((i, keys, kills)) = seph_loops(g, p).into_iter().find(|x| x.0 == arg as usize) else { return Ok(false) };
    run_loop(g, p, i, &keys, kills)
}

/// mine.loop_need: card names that would complete a loop (with what is on the battlefield plus `extra` names),
/// killing loops first
pub fn loop_need<'a>(g: &'a Game, p: PlayerId, extra: &[&'a str]) -> Vec<&'static str> {
    if loops_blocked(g, p) {
        return vec![];
    }
    let mut names = names_bf(g, p);
    for &n in extra {
        if !names.contains(&n) {
            names.push(n);
        }
    }
    let mut want: Vec<&'static str> = vec![];
    for kills_first in [true, false] {
        for l in LOOPS.iter().filter(|l| l.kills == kills_first) {
            let groups = loop_groups(g, p, l, &names);
            let missing: Vec<&[&str]> =
                groups.iter().copied().filter(|grp| !grp.iter().any(|n| names.contains(n))).collect();
            if missing.len() == 1 && (loop_kills(l.name, &names) || l.name.ends_with("Finks")) {
                for &n in missing[0] {
                    // a piece the deck does not play can never be fetched or reanimated (Priest of Gix in a list without it)
                    let played = g.player(p).deck_names.is_empty()
                        || g.player(p).deck_names.iter().any(|&c| &*g.db.get(c).name == n);
                    if played && !want.contains(&n) {
                        want.push(n);
                    }
                }
            }
        }
    }
    want
}

/// mine.loop_prio: Sephiroth's cast priority for a loop piece in hand: it completes a loop / it is one of two pieces
/// down
pub fn loop_prio(g: &Game, p: PlayerId, c: CardId) -> Option<i32> {
    let n = &*g.db.get(c).name;
    if !loop_card(n) || loops_blocked(g, p) {
        return None;
    }
    if loop_need(g, p, &[]).contains(&n) {
        return Some(85);
    }
    let names = names_bf(g, p);
    for l in &LOOPS {
        let groups = loop_groups(g, p, l, &names);
        if groups.iter().any(|grp| grp.contains(&n))
            && groups.iter().filter(|grp| grp.iter().any(|x| names.contains(x))).count() >= 1
        {
            return Some(55);
        }
    }
    None
}

// ======================================================== Ephemerate and the flicker package: your decks' AI
/// t2.blink_value: how much re-entering is worth for p's permanent m. (A copy of t2.py's, which impls/t2.rs ports:
/// use that one once it's merged.)
fn t2_blink_value(g: &Game, _p: PlayerId, m: PermId) -> f64 {
    let x = g.perm(m);
    let Some(cd) = x.cd else { return 0.0 };
    if x.token || x.is_cmd {
        return 0.0;
    }
    let mut v = crate::dsl::etb_value(g, cd) as f64;
    if g.registry.get(cd).is_some_and(|i| i.etb.is_some()) {
        v += 3.0;
    }
    const ORINGS: [&str; 5] =
        ["Oblivion Ring", "Banishing Light", "Detention Sphere", "Cast Out", "Journey to Nowhere"];
    if ORINGS.contains(&&*g.db.get(cd).name) {
        v = 0.0;
    }
    v
}

/// t2.blink: exile m and return it under its owner's control (it enters again, untapped, summoning sick); blink
/// chains stop at three deep. (A copy of t2.py's, which impls/t2.rs ports: use that one once it's merged.)
pub fn t2_blink(g: &mut Game, _p: PlayerId, m: PermId) -> Res<Option<PermId>> {
    let x = g.perm(m);
    if x.token || x.cd.is_none() || !x.on_bf || g.blink_depth >= 3 {
        return Ok(None);
    }
    g.blink_depth += 1;
    let r = (|| {
        let x = g.perm(m);
        let (cd, owner, cmd) = (x.cd.unwrap(), x.orig, x.is_cmd);
        leave(g, m)?;
        let n = enter(g, owner, cd, Enter { orig: Some(owner), ..Enter::default() })?;
        g.perm_mut(n).is_cmd = cmd;
        exiled_from_bf(g, m, Some(n))?;
        crate::glog!(g, "    {} is blinked", g.db.get(cd).name);
        Ok(Some(n))
    })();
    g.blink_depth -= 1;
    r
}

/// mine.blink_worth: what blinking p's creature m is worth: its enter effect (hand-tagged or compiled)
pub fn blink_worth(g: &Game, p: PlayerId, m: PermId) -> f64 {
    if g.perm(m).orig != p {
        return 0.0; // it would return to its owner
    }
    if let Some(v) = crate::impls::karn_gilded::reenter_now(g, p, m) {
        return v; // Karn, Gilded Guardian: above the 2.0 enters floor, or the guard would leak past it
    }
    if card_tag(g, m, Tag::Bahamut) {
        return etb_value(g, p, m); // its restart, not a flat enter hook
    }
    let (a, b) = (t2_blink_value(g, p, m), etb_value(g, p, m));
    if b > a { b } else { a }
}

/// mine.flicker_worth: Soulherder, Conjurer's Closet, Teleportation Circle, Flickering Hound, Restoration Angel:
/// blink_worth, less the +1/+1 counters lost (etb_value's count) and the Equipment that falls off (Nim Deathmantle);
/// never a token or a creature that would return to another owner
pub fn flicker_worth(g: &Game, p: PlayerId, m: PermId) -> f64 {
    let x = g.perm(m);
    if x.token || x.cd.is_none() || x.orig != p {
        return 0.0;
    }
    let mut v = blink_worth(g, p, m);
    if x.plus > 0 {
        v = v.min(etb_value(g, p, m));
    }
    v - 1.5 * g.player(p).perms.iter().filter(|&&e| g.perm(e).attached == Some(m)).count() as f64
}

/// mine.resto_cast: flash in Restoration Angel from hand: its enters trigger blinks your non-Angel creature m (a
/// removal spell aimed at it fizzles). True if m got away
pub fn resto_cast(g: &mut Game, p: PlayerId, m: PermId, why: &str) -> Res<bool> {
    let Some(c) = g.db.id("Restoration Angel").filter(|c| g.player(p).hand.contains(c)) else { return Ok(false) };
    if !on_bf_of(g, p, m)
        || g.perm(m).token
        || has_type(g, m, "angel")
        || !castable(g, p, c, "hand")
    {
        return Ok(false);
    }
    // (a creature spell: nothing takes it)
    let Some((p, _)) = crate::ai::decks::pay_card(g, p, c, 0, Ctx::default())? else { return Ok(false) };
    g.resto_target = Some(m);
    let r = enter(g, p, c, Enter { was_cast: true, ..Enter::default() });
    g.resto_target = None;
    r?;
    g.player_mut(p).stat(intern(&format!("resto_{why}")), 1);
    Ok(!on_bf_of(g, p, m))
}

/// mine.ephemerate_cast: cast Ephemerate from hand on your creature m: exile it and return it (it enters again,
/// untapped and new, so a removal spell aimed at it fizzles); the card is exiled and cast again for free at your next
/// upkeep (rebound). True if m got away (false if Ephemerate couldn't be cast or was countered)
pub fn ephemerate_cast(g: &mut Game, p: PlayerId, m: PermId, why: &str) -> Res<bool> {
    let Some(c) = g.db.id("Ephemerate").filter(|c| g.player(p).hand.contains(c)) else { return Ok(false) };
    if !on_bf_of(g, p, m)
        || g.perm(m).token
        || !castable(g, p, c, "hand")
        || !crate::engine::mana::can_pay_cast(g, p, c, 0, "W")
    {
        return Ok(false);
    }
    if !crate::engine::mana::pay_cast(g, p, c, 0, "W")?.checked() {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    crate::glog!(g, "  {} casts Ephemerate on {} ({why})", g.player(p).name, g.perm(m).name);
    let imp = if why == "protection" { 6.0 } else { 3.0 };
    let aimed = Ctx { target: Some(m), ..Ctx::default() };
    let Some((who, now)) = cast_window(g, p, c, "hand", aimed, imp, vec![])? else { return Ok(false) };
    if who != p {
        // taken: it blinks a creature of theirs if they aimed it at one, and there is no rebound for them
        g.player_mut(p).gy.push(c);
        if let Some(t) = crate::engine::stack::still_aimed(g, who, p, c, &now) {
            t2_blink(g, who, t)?;
        }
        return Ok(false);
    }
    let m = now.target.unwrap_or(m);
    let pl = g.player_mut(p);
    pl.exile.push(c);
    pl.rebound.push(c);
    pl.stat(intern(&format!("ephemerate_{why}")), 1);
    if on_bf_of(g, p, m) {
        t2_blink(g, p, m)?;
    }
    Ok(true)
}

/// --- generic-paths: a Tier 6 seat (its flicker spells start its combo lines)
fn t6(g: &Game, p: PlayerId) -> bool {
    crate::impls::t6_plans::is_t6(g, p)
}

/// instant {W}: blinks your creature, in response to targeted removal (the spell fizzles) or for its enter effect;
/// rebound: cast again free at your next upkeep on the best enter-effect creature. Your decks: blink the creature with
/// the best enters-the-battlefield effect (Archon of Cruelty, Grave Titan); kept in hand while it is the only
/// protection for a bomb. --- generic-paths (2026-11-01): any deck but Tier 6 (its combo lines start with the
/// flicker spells, `t6_combos_t6`). It was gated to JD's decks with their hand AI on, none of which holds it, so no
/// deck had a value play for it (t2's `value_blink` is replaced by this one).
fn ephemerate_value(g: &mut Game, c: CardId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    if crate::human::is_human(g, p)
        || t6(g, p)
        || !g.player(p).hand.contains(&c)
        || !crate::engine::mana::can_pay_cast(g, p, c, 0, "W")
    {
        return Ok(vec![]);
    }
    let cands: Vec<(f64, PermId)> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && !g.perm(m).phased && !g.perm(m).token)
        // Ephemerate is white: a creature with protection from white is no target
        .filter(|&m| !crate::engine::values::protected_from(g, m, g.db.get(c).colors))
        .map(|m| (blink_worth(g, p, m), m))
        .filter(|x| x.0 >= 3.0)
        .collect();
    let Some((bv, m)) = first_max(&cands, |x| x.0) else { return Ok(vec![]) };
    let keep =
        if g.player(p).perms.iter().any(|&x| g.is_creature(x) && g.perm(x).cd.is_some_and(|cd| g.db.get(cd).bomb >= 6))
        {
            2.5
        } else {
            0.0
        };
    Ok(vec![Opt {
        utility: bv - 2.0 - keep, // two blinks with rebound
        label: format!("Ephemerate (blink {})", g.perm(m).name),
        act: Some(Action::Plan { f: ephemerate_go, arg: m.0 as i64 }),
    }])
}

fn ephemerate_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    ephemerate_cast(g, p, PermId(arg as u32), "value")
}

/// Momentary Blink ({1}{W} instant, flashback {3}{U}): blink your creature `m`, from the hand or (flashback, exiled
/// after) from the graveyard. In response to removal the spell fizzles, as with Ephemerate. True if it resolved.
pub fn momentary_blink_cast(g: &mut Game, p: PlayerId, m: PermId, why: &str) -> Res<bool> {
    let Some(c) = g.db.id("Momentary Blink") else { return Ok(false) };
    let from_hand = g.player(p).hand.contains(&c);
    if !from_hand && !g.player(p).gy.contains(&c) {
        return Ok(false);
    }
    let (gn, pips, zone) = if from_hand { (1, "W", "hand") } else { (3, "U", "gy") };
    if !on_bf_of(g, p, m)
        || g.perm(m).token
        || !castable(g, p, c, zone)
        || !crate::engine::mana::can_pay_cast(g, p, c, gn, pips)
    {
        return Ok(false);
    }
    // the spell is white (from either zone): a creature with protection from white is no target
    if crate::engine::values::protected_from(g, m, g.db.get(c).colors) {
        return Ok(false);
    }
    if !crate::engine::mana::pay_cast(g, p, c, gn, pips)?.checked() {
        return Ok(false);
    }
    if from_hand {
        remove_card(&mut g.player_mut(p).hand, c);
    } else {
        remove_card(&mut g.player_mut(p).gy, c);
    }
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    crate::glog!(
        g,
        "  {} casts Momentary Blink{} on {} ({why})",
        g.player(p).name,
        if from_hand { "" } else { " (flashback)" },
        g.perm(m).name
    );
    let imp = if why == "protection" { 6.0 } else { 3.0 };
    let aimed = Ctx { target: Some(m), ..Ctx::default() };
    let Some((who, now)) = cast_window(g, p, c, zone, aimed, imp, vec![])? else { return Ok(false) };
    let pl = g.player_mut(p);
    if from_hand {
        pl.gy.push(c)
    } else {
        pl.exile.push(c)
    }
    if who != p {
        if let Some(t) = crate::engine::stack::still_aimed(g, who, p, c, &now) {
            t2_blink(g, who, t)?;
        }
        return Ok(false);
    }
    let m = now.target.unwrap_or(m);
    g.player_mut(p).stat(intern(&format!("momentary_blink_{why}")), 1);
    if on_bf_of(g, p, m) {
        t2_blink(g, p, m)?;
    }
    Ok(true)
}

/// Momentary Blink for value: blink the creature with the best enters-the-battlefield effect (one blink, then the
/// flashback). Kept in hand while a bomb is out and it is the protection. --- generic-paths: any deck, as Ephemerate.
fn momentary_blink_value(g: &mut Game, c: CardId, p: PlayerId, _post: Option<bool>) -> Res<Vec<Opt>> {
    let from_hand = g.player(p).hand.contains(&c);
    let (gn, pips) = if from_hand { (1, "W") } else { (3, "U") };
    if crate::human::is_human(g, p) || t6(g, p) || !crate::engine::mana::can_pay_cast(g, p, c, gn, pips) {
        return Ok(vec![]);
    }
    let cands: Vec<(f64, PermId)> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && !g.perm(m).phased && !g.perm(m).token)
        // Momentary Blink is white: a creature with protection from white is no target
        .filter(|&m| !crate::engine::values::protected_from(g, m, g.db.get(c).colors))
        .map(|m| (blink_worth(g, p, m), m))
        .filter(|x| x.0 >= 3.0)
        .collect();
    let Some((bv, m)) = first_max(&cands, |x| x.0) else { return Ok(vec![]) };
    let keep = if g.player(p).perms.iter().any(|&x| {
        g.is_creature(x)
            && g.perm(x).cd.is_some_and(|cd| crate::ai::reanimate::sbomb(g, cd) >= crate::ai::reanimate::BOMB_BOARD)
    }) && from_hand
    {
        2.5
    } else {
        0.0
    };
    Ok(vec![Opt {
        utility: bv - 1.5 - keep,
        label: format!("Momentary Blink (blink {})", g.perm(m).name),
        act: Some(Action::Plan { f: momentary_blink_go, arg: m.0 as i64 }),
    }])
}

fn momentary_blink_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    momentary_blink_cast(g, p, PermId(arg as u32), "value")
}

// ------------------------------------------------------------------ registry
// ------------------------------------------------------------------ Relic of Legends
/// Tap an untapped legendary creature you control: add one mana of any colour (summoning sickness doesn't matter).
/// The AI offers a legend that is summoning sick, or any legend once combat is over or on the opponents' turns.
fn relic_mana(g: &Game, src: Src, p: PlayerId, units: &[Unit]) -> Vec<Unit> {
    if g.perm(src).owner != p {
        return vec![];
    }
    let used: Vec<PermId> =
        units.iter().filter_map(|w| if let Source::Perm(m) = w.src { Some(m) } else { None }).collect();
    let free_now = g.active != Some(p) || matches!(g.step, crate::state::Step::Main2 | crate::state::Step::End);
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            !x.tapped
                && !x.phased
                && g.is_creature(m)
                && !used.contains(&m)
                && x.cd.is_some_and(|c| g.db.get(c).tag(Tag::Leg))
                && (x.sick || free_now)
        })
        .map(|m| Unit::free(Source::Perm(m), crate::cards::Colors::ALL, 1))
        .collect()
}

// ------------------------------------------------------------------ Latulla's Orders
/// Latulla's Orders: a flash Aura on your best creature (common.own_host)
static LATULLA_SPEC: super::common::AuraSpec = super::common::AURA;

/// whenever the enchanted creature deals combat damage to the defending player, you may destroy target artifact that
/// player controls: their most valuable one you can target
fn latulla_hit(g: &mut Game, src: Src, _p: PlayerId, a: PermId, d: PlayerId, _dmg: i32) -> Res {
    if !g.perm(src).on_bf || g.perm(src).attached != Some(a) {
        return Ok(());
    }
    let o = g.perm(src).owner;
    let arts: Vec<PermId> = g
        .player(d)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            !g.perm(m).phased
                && crate::engine::values::is_artifact_perm(g, m)
                && !crate::engine::values::untargetable(g, m)
        })
        .collect();
    let Some(t) = first_max(&arts, |m| crate::engine::values::pval(g, m)) else { return Ok(()) };
    if trigger_window(g, o, Some(src), "destroy an artifact", None)? {
        apply_removal(g, Some(o), t, "destroy", None)?;
    }
    Ok(())
}

/// Sneak Attack's effect; putting a card onto the battlefield is not casting it.
pub fn sneak_put(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<PermId>> {
    if !g.db.get(c).creature {
        return Ok(None);
    }
    let Some(i) = g.player(p).hand.iter().position(|&x| x == c) else { return Ok(None) };
    g.player_mut(p).hand.remove(i);
    crate::glog!(g, "    {} puts {} onto the battlefield (Sneak Attack)", g.player(p).name, g.db.get(c).name);
    let m = enter(g, p, c, Enter::default())?;
    g.perm_mut(m).data.set(DataKey::SneakAttack, Val::Player(p));
    super::partials::eot_kw(g, m, "haste");
    Ok(Some(m))
}

fn sneak_candidates(g: &Game, p: PlayerId) -> Vec<CardId> {
    g.player(p)
        .hand
        .iter()
        .copied()
        .filter(|&c| {
            let d = g.db.get(c);
            let (gn, pips) = cost_of(g, p, c).parts();
            d.creature && d.tgh > 0 && !can_pay_price(g, p, c, gn, &pips, false)
        })
        .collect()
}

pub(crate) fn sneak_worth(g: &Game, p: PlayerId, c: CardId) -> f64 {
    if &*g.db.get(c).name == "Blightsteel Colossus" && g.opps(p).next().is_some() {
        return 100.0;
    }
    card_worth(g, p, c, false) / 10.0 + crate::dsl::etb_value(g, c) as f64 + g.db.get(c).pow as f64 / 2.0
}

fn sneak_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post != Some(false)
        || g.active != Some(p)
        || g.player(p).combat_no != 0
        || !g.perm(src).on_bf
        || g.perm(src).phased
        || !can_pay(g, p, 0, "R", false)
    {
        return Ok(vec![]);
    }
    Ok(sneak_candidates(g, p)
        .into_iter()
        .map(|c| Opt {
            utility: if &*g.db.get(c).name == "Blightsteel Colossus" { 8.0 } else { 2.0 + sneak_worth(g, p, c) / 10.0 },
            label: format!("Sneak Attack: {}", g.db.get(c).name),
            act: Some(Action::Ability { src, f: sneak_go, arg: c.0 as i64 }),
        })
        .collect())
}

fn sneak_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    if !g.perm(src).on_bf || g.perm(src).phased || !can_pay(g, p, 0, "R", false) {
        return Ok(false);
    }
    if !pay(g, p, 0, "R", false)?.ok() {
        return Ok(false);
    }
    ability_run(
        g,
        p,
        Some(src),
        None,
        "put a creature card from your hand onto the battlefield",
        Some(5.0),
        None,
        |g| {
            let c = CardId(arg as u16);
            let pick = if g.player(p).hand.contains(&c) && g.db.get(c).creature {
                Some(c)
            } else {
                max_by(&sneak_candidates(g, p), |c| sneak_worth(g, p, c))
            };
            if let Some(c) = pick {
                sneak_put(g, p, c)?;
            }
            Ok(())
        },
    )?;
    Ok(true)
}

fn sneak_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if sneak_candidates(g, p).is_empty() { 30 } else { 70 }
}

/// **Manaform Hellkite** (flying): "Whenever you cast a noncreature spell, create an X/X red Dragon Illusion creature
/// token with flying and haste, where X is the amount of mana spent to cast that spell. Exile that token at the
/// beginning of the next end step."
fn manaform(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let o = g.perm(src).owner;
    if caster != o || g.db.get(c).creature || g.db.get(c).land {
        return Ok(());
    }
    let x = crate::engine::cast::mana_spent_on(g, c) as i32;
    if !trigger_window(g, o, Some(src), &format!("a {x}/{x} Dragon Illusion"), Some(2.0))? {
        return Ok(());
    }
    let mut data = crate::state::PermData::default();
    data.set(DataKey::EndExile, Val::Player(o));
    let spec = Tokens {
        fly: true,
        sick: false,
        color: Some(crate::cards::Colors::from_letters("R")),
        types: vec![intern("dragon"), intern("illusion")],
        data,
        ..Tokens::new(1, x)
    };
    make_tokens(g, o, spec)?;
    Ok(())
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let sneak = r.card(db, "Sneak Attack")?;
    sneak.options = Some(sneak_options);
    sneak.prio = Some(sneak_prio);
    super::common::aura(r, db, "Latulla's Orders", &LATULLA_SPEC)?;
    r.card(db, "Triple Triad")?.upkeep = Some(triad_upkeep);
    r.card(db, "Latulla's Orders")?.combat_damage = Some(latulla_hit);
    r.card(db, "Barad-dûr")?.land_options = Some(baraddur);
    r.card(db, "Bloodsoaked Insight // Sanguine Morass")?.hand_options = Some(insight);
    r.card(db, "Birgi, God of Storytelling")?.hand_options = Some(harnfel_opt);
    r.card(db, "Birgi, God of Storytelling // Harnfel, Horn of Bounty")?.hand_options = Some(harnfel_opt);
    r.card(db, BRAIN_FREEZE)?.resolve = Some(brain_freeze);
    r.card(db, GRAPESHOT)?.resolve = Some(grapeshot);
    r.card(db, "Iron Man, Armored Avenger")?.attack = Some(ironman);
    r.card(db, "War Machine, Avenging Arsenal")?.attack = Some(warmachine);
    let k = r.card(db, "Kefka, Court Mage // Kefka, Ruler of Ruin")?;
    k.attack = Some(kefka_attack);
    k.etb = Some(kefka_etb);
    k.lose_life = Some(kefka_ruin_draw);
    k.options = Some(kefka_ruin);
    r.card(db, "Scarlet Witch, Chaotic Avenger")?.combat_damage = Some(witch);
    r.card(db, "Urabrask, Heretic Praetor")?.upkeep = Some(urabrask);
    r.card(db, "Vision, Synthezoid Avenger")?.cast = Some(vision);
    r.card(db, "Vraska, Betrayal's Sting")?.options = Some(vraska);
    let k = r.card(db, "Kindred Discovery")?;
    k.etb = Some(kindred_etb);
    k.attack = Some(kindred_attack);
    // Sephiroth
    r.card(db, "Displacer Kitten")?.cast = Some(kitten);
    r.card(db, "Manaform Hellkite")?.cast = Some(manaform);
    let k = r.card(db, "Nim Deathmantle")?;
    k.creature_to_gy = Some(nim_return);
    k.options = Some(nim_equip);
    let k = r.card(db, "Triskelion")?;
    k.etb = Some(trisk_etb);
    at_once(k, Event::Etb, true); // (no trigger window: Python runs it at once)
    k.options = Some(trisk_ping);
    r.card(db, "Strip Mine")?.land_options = Some(strip);
    r.card(db, "Necromancy")?.hand_options = Some(necro_flash);
    let k = r.card(db, BAHAMUT)?;
    k.etb = Some(bahamut_enters);
    *k = k.enter_setup(crate::hooks::Event::Etb); // a Saga: its lore counter is put as it enters (CR 714.3a)
    k.main1 = Some(bahamut_main1);
    at_once(k, Event::Main1, true); // main1 isn't a triggered event in Python: its hooks run at once
    k.as_enters = Some(bahamut_as_enters);
    k.saga = Some((bahamut_wants_lore, bahamut_proliferated)); // CI.SAGA: Karn's Bastion and proliferate
    r.card(db, "Ephemerate")?.hand_options = Some(ephemerate_value);
    r.card(db, "Momentary Blink")?.hand_options = Some(momentary_blink_value);
    r.card(db, "Momentary Blink")?.prio = Some(no_prio); // cast by its own options and as protection, never as a plain spell
    // Veyran
    r.card(db, "Muldrotha, the Gravetide")?.options = Some(muldrotha);
    let k = r.card(db, "Thousand-Year Storm")?;
    k.cast = Some(storm);
    k.copycast = Some(storm_copycast);
    let c = r.card(db, "Alania, Divergent Storm")?;
    c.cast = Some(alania);
    r.card(db, "Ral, Storm Conduit")?.options = Some(ral);
    for (name, ..) in PREPARED {
        r.card(db, name)?.options = Some(prepared_opt);
    }
    r.card(db, "Emeritus of Ideation // Ancestral Recall")?.attack = Some(ideation_attack);
    r.card(db, "Expressive Iteration")?.resolve = Some(iteration);
    r.card(db, "Flow State")?.resolve = Some(flow);
    r.card(db, "Stock Up")?.resolve = Some(stock);
    r.card(db, "Visions of Beyond")?.resolve = Some(visions);
    r.card(db, "Banishing Betrayal")?.resolve = Some(betrayal);
    r.card(db, "Prismari Charm")?.resolve = Some(charm);
    r.card(db, "Reenact the Crime")?.resolve = Some(reenact);
    r.card(db, "Return the Favor")?.hand_cast = Some(rtf_copy);
    r.card(db, "Desolate Lighthouse")?.land_options = Some(lighthouse);
    r.card(db, "Spectacle Summit")?.land_options = Some(summit);
    // the rest of the Sauron section, and the shared cards
    let k = r.card(db, "Metallic Mimic")?;
    k.etb = Some(mimic);
    at_once(k, Event::Etb, true);
    let k = r.card(db, "Reconnaissance Mission")?;
    k.combat_damage = Some(recon);
    k.hand_options = Some(recon_cycle);
    r.card(db, "Ral Zarek, Guest Lecturer")?.options = Some(ralz);
    r.card(db, "Plaza of Heroes")?.land_cols = Some(plaza_colors);
    r.card(db, "Unclaimed Territory")?.land_cols = Some(territory_colors);
    let cavern = r.card(db, "Cavern of Souls")?;
    cavern.land_cols = Some(territory_colors); // any colour for a creature spell of the named type
    cavern.land_etb = Some(cavern_etb);
    r.card(db, "Andúril, Flame of the West")?.attack = Some(anduril);
    r.card(db, "Lord of the Nazgûl")?.cast = Some(nazgul);
    r.card(db, "Palantír of Orthanc")?.end_step = Some(palantir);
    r.card(db, "Twinflame")?.hand_options = Some(twinflame);
    r.card(db, "Galvanic Iteration")?.resolve = Some(galvanic);
    let k = r.card(db, "Fiery Emancipation")?;
    k.etb = Some(emancipation_live);
    at_once(k, Event::Etb, true);
    let k = r.card(db, DOCENT)?;
    k.etb = Some(docent_in);
    at_once(k, Event::Etb, true);
    k.grant_kw = Some(final_fly);
    k.sba = Some(docent_latch); // (Rust only: keeps it transformed; see is_final)
    r.creature_pt.push(final_iteration);
    r.card(db, "Manamorphose")?.resolve = Some(manamorphose);
    r.card(db, "Relic of Legends")?.extra_mana = Some(relic_mana);
    Ok(())
}

// ======================================================== Triple Triad
/// Triple Triad ({3}{R}{R}{R} enchantment): at the beginning of your upkeep, each player exiles the top card of their
/// library; until end of turn you may play the card you own exiled this way and each other card exiled this way with
/// lesser mana value than it, without paying their mana costs.
///
/// Modeled whole, with one simplification for the AI: it plays its cards at once, in the upkeep, highest mana value first
/// (a sorcery-speed card would wait for the main phase), every card it can use: lands only while a land drop is left,
/// never an Aura (no host to choose) or a counterspell (nothing to counter at upkeep). A person gets a permission for
/// the turn instead (`triad_person`). A card taken
/// from an opponent stays theirs (it goes back to their graveyard or exile); a card not played stays in exile.
pub fn triad_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner
        || !g.perm(src).on_bf
        || !trigger_window(g, p, Some(src), "each player exiles the top card of their library", Some(6.0))?
    {
        return Ok(());
    }
    let mut exiled: Vec<(CardId, PlayerId)> = vec![];
    for i in 0..g.players.len() {
        let q = PlayerId(i as u8);
        if !g.player(q).alive {
            continue;
        }
        if let Some(c) = g.player_mut(q).library.pop() {
            g.player_mut(q).exile.push(c);
            crate::glog!(g, "    Triple Triad exiles {} from {}'s library", g.db.get(c).name, g.player(q).name);
            exiled.push((c, q));
        }
    }
    let Some(&(mine, _)) = exiled.iter().find(|&&(_, q)| q == p) else { return Ok(()) };
    let top = g.db.get(mine).cmc;
    let mut playable: Vec<(CardId, PlayerId)> =
        exiled.into_iter().filter(|&(c, q)| (q == p && c == mine) || g.db.get(c).cmc < top).collect();
    playable.sort_by_key(|&(c, _)| std::cmp::Reverse(g.db.get(c).cmc));
    if crate::human::is_human(g, p) {
        return triad_person(g, p, playable);
    }
    for (c, d) in playable {
        if g.over || !g.player(p).alive {
            break;
        }
        let Some(i) = g.player(d).exile.iter().position(|&x| x == c) else { continue };
        let def = g.db.get(c);
        let (land, perm, spell) = (def.land, def.perm, def.instant || def.sorcery);
        if (def.has_subtype("aura") && !land) || def.tag(Tag::Ctr) || !(land || perm || spell) {
            continue;
        }
        if !land && !castable(g, p, c, "exile") {
            continue; // a lock: it stays exiled
        }
        if land {
            if g.player(p).lands_played >= 1 + crate::cardcode::extra_lands(g, p) + g.player(p).extra_land_now {
                continue;
            }
            g.player_mut(d).exile.remove(i);
            crate::engine::turn::play_land_card(g, p, c, "plays")?; // Triple Triad: a land drop
        } else if !crate::engine::cast::ai_wastes_free_cast(g, p, c)
            && crate::engine::cast::pay_free_resolving(g, p, c, "exile")?.ok()
        {
            // cast from d's exile: not cast, it stays there; a spell goes back to d's graveyard
            cast_card(g, p, c, "exile", Ctx { owner: Some(d), ..Ctx::default() })?;
        }
    }
    Ok(())
}

/// Triple Triad for a person: every playable card (their own, and each other with lesser mana value) becomes a
/// permission to play it free until end of turn (`human::triggers_t1::allow_free_play`); the person plays them, in any
/// order and at the timing each card allows, from the exiled cards listed for the turn. One not played stays in its
/// owner's exile.
fn triad_person(g: &mut Game, p: PlayerId, playable: Vec<(CardId, PlayerId)>) -> Res {
    for (c, d) in playable {
        crate::human::triggers_t1::allow_free_play(g, p, c, d, "Triple Triad");
    }
    Ok(())
}

/// speed metrics (reports): the Sauron plan milestone `army_hit`, the first combat damage to a player by an Army
/// (set for every deck; only the sauron report reads it)
pub fn army_hit_milestone(g: &mut Game, p: PlayerId) {
    let turns = g.player(p).turns;
    g.player_mut(p).milestone.entry("army_hit").or_insert(turns);
}

/// Deflecting Swat: cast for {2}{R}, or free with the commander out, it sends the targeted spell at the best
/// permanent the caster has. True if it did.
fn veyran_protect_swat(g: &mut Game, owner: PlayerId, kind: Sym, actor: PlayerId, spell: CardId) -> Res<bool> {
    if let Some(sw) = g.db.id("Deflecting Swat").filter(|c| g.player(owner).hand.contains(c)) {
        let free = commander_out(g, owner);
        let alt: Vec<PermId> = g
            .player(actor)
            .perms
            .iter()
            .copied()
            .filter(|&x| !g.perm(x).phased && !untargetable(g, x) && (g.is_creature(x) || kind != "dmg"))
            // (Abrade protected against was aimed at a creature of ours: it stays at a creature)
            .filter(|&x| g.is_creature(x) || !g.db.get(spell).tag(crate::tag::Tag::Alsoart))
            .collect();
        // (a new target the spell's own words take: CR 115.7a)
        let legal = crate::human::legal::spell_targets(g, actor, spell);
        let alt: Vec<PermId> = alt
            .into_iter()
            .filter(|&x| legal.as_ref().is_none_or(|l| l.contains(&crate::human::Target::Perm(x))))
            .collect();
        // free with the commander out, but still taxed (Defense Grid): `pay_free` pays the increases
        let cost = (!free).then(|| crate::engine::mana::named_cost(g, owner, sw, 2, "R"));
        if !alt.is_empty()
            && let Some(who) = cast_response(g, owner, sw, cost.as_ref())?
        {
            // the new target is the choice of whoever controls the Swat: taken (Commandeer), a person picks one or
            // leaves it, and the AI that took it leaves it (the spell it redirects is its own)
            let t = if who == owner {
                first_max(&alt, |x| pval(g, x))
            } else if crate::human::is_human(g, who) {
                // (keeping it comes first, as for Commandeer's new targets)
                let mut labels = vec!["keep the target".to_string()];
                labels.extend(alt.iter().map(|&x| g.perm(x).name.to_string()));
                let prompt = format!("Deflecting Swat: you may choose a new target for {}", g.db.get(spell).name);
                crate::human::choices::choose_one(g, who, "target", &prompt, &labels)?.checked_sub(1).map(|k| alt[k])
            } else {
                None
            };
            let Some(t) = t else { return Ok(false) };
            crate::glog!(
                g,
                "    {} casts Deflecting Swat: {} now targets {}",
                g.player(owner).name,
                g.db.get(spell).name,
                g.perm(t).name
            );
            apply_removal(g, Some(actor), t, kind, Some(spell))?;
            return Ok(true);
        }
    }
    Ok(false)
}

/// a hand-written priority of 0: the card is cast only by its own options
fn no_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    0
}
