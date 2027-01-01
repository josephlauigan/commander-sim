//! Tier 6 batch `legends2`: Sisay's legends and interaction (Magda, The Queen of Dale, Tataru Taru, Teferi, Who Slows
//! the Sunset, Spider-Woman, Ertai Resurrected, Legolas's Quick Reflexes, Colossal Skyturtle, Wan Shi Tong). Cards only:
//! no engine file is touched; what needs the engine is listed in rust/agents/engine-needs-legends2.md.

use super::common::{WalkerAb, walker};
use super::partials::{at_once, best_opp_creature, best_opp_nonland, eot_kw, first_max, on};
use crate::cards::{CardDb, Colors, Types};
use crate::engine::cast::discard_worst;
use crate::engine::cast::{cast_card, castable};
use crate::engine::choice::{self, Slot, Spec, Tgt, TrigChoice};
use crate::engine::life::gain;
use crate::engine::mana::{can_pay, can_pay_price, cost_of, pay, pay_price};
use crate::engine::removal::apply_removal;
use crate::engine::repl;
use crate::engine::stack::cast_window;
use crate::engine::stack::{
    ability_window, ability_window_card, ai_counter_threshold, counter_aim, resolve_counter, target_window,
    trigger_window, value_seen_by,
};
use crate::engine::tutors::{card_worth, shuffle_library};
use crate::engine::values::is_artifact_perm as is_artifact;
use crate::engine::values::{card_name, once_per_turn, pval, threat};
use crate::engine::zones::{Enter, Tokens, add_treasure, draw, enter, make_tokens, max_by, min_by, searchable};
use crate::flow::Res;
use crate::hooks::{Action, Call, Event, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::StackKind;
use crate::state::{Ctx, Game};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn ability(utility: f64, label: &str, src: PermId, f: crate::hooks::AbilityFn, arg: i64) -> Opt {
    Opt { utility, label: label.into(), act: Some(Action::Ability { src, f, arg }) }
}

fn remove_card(v: &mut Vec<CardId>, c: CardId) {
    if let Some(i) = v.iter().position(|&x| x == c) {
        v.remove(i);
    }
}

// ================================================================== Magda, Brazen Outlaw
const MAGDA: &str = "Magda, Brazen Outlaw";

/// a Dwarf creature permanent (a changeling counts)
fn is_dwarf(g: &Game, m: PermId) -> bool {
    g.is_creature(m)
        && g.perm(m).cd.is_some_and(|c| {
            let d = g.db.get(c);
            d.has_subtype("dwarf") || d.has_kw("changeling")
        })
}

/// the Magdas p controls (not phased out), other than `except`
fn magdas(g: &Game, p: PlayerId, except: Option<PermId>) -> usize {
    g.player(p).perms.iter().filter(|&&y| Some(y) != except && live(g, y) && card_name(g, y) == Some(MAGDA)).count()
}

/// other Dwarves you control get +1/+0 (one per Magda), read from `creature_pt` while `g.selfpt` is on
fn magda_pt(g: &Game, m: PermId) -> (i32, i32) {
    if !is_dwarf(g, m) {
        return (0, 0);
    }
    (magdas(g, owner(g, m), Some(m)) as i32, 0)
}

fn magda_as(g: &mut Game, _p: PlayerId, _m: PermId) -> Res {
    g.selfpt = true;
    Ok(())
}

/// whenever a Dwarf you control becomes tapped for mana (the mana-tapped event): a Treasure
fn magda_mana(g: &mut Game, src: Src, p: PlayerId, m: PermId, _n: u32) -> Res {
    if live(g, src) && owner(g, src) == p && owner(g, m) == p && is_dwarf(g, m) {
        super::card_models3::tapped_now(g, src, m);
        add_treasure(g, p, 1)?;
        crate::glog!(g, "    {} makes a Treasure ({} tapped)", g.perm(src).name, g.perm(m).name);
    }
    Ok(())
}

/// whenever a Dwarf you control becomes tapped by attacking: a Treasure each (one trigger window for all of them)
fn magda_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if !live(g, src) || owner(g, src) != p {
        return Ok(vec![]);
    }
    let k = atk.iter().filter(|&&m| owner(g, m) == p && g.perm(m).tapped && is_dwarf(g, m)).count();
    let dw: Vec<PermId> = atk.iter().copied().filter(|&m| owner(g, m) == p && is_dwarf(g, m)).collect();
    for m in dw {
        super::card_models3::tapped_now(g, src, m);
    }
    if k > 0 && trigger_window(g, p, Some(src), &format!("create {k} Treasure"), None)? {
        add_treasure(g, p, k as i32)?;
    }
    Ok(vec![])
}

/// whenever a Dwarf you control becomes tapped some other way (a tap cost, convoke, an effect, an opponent's tapper):
/// the general "becomes tapped" event, read at state checks (`card_models3::newly_tapped`; card-models-3)
fn magda_sba(g: &mut Game, src: Src) -> Res {
    if !live(g, src) {
        return Ok(());
    }
    let p = owner(g, src);
    let dwarves: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| live(g, m) && is_dwarf(g, m)).collect();
    let k = super::card_models3::newly_tapped(g, src, &dwarves).len();
    if k > 0 && trigger_window(g, p, Some(src), &format!("create {k} Treasure"), None)? {
        add_treasure(g, p, k as i32)?;
        crate::glog!(g, "    {} makes {k} Treasure (a Dwarf became tapped)", g.perm(src).name);
    }
    Ok(())
}

/// the artifact or Dragon card Magda fetches: the best by worth
fn magda_pick(g: &Game, p: PlayerId) -> Option<CardId> {
    let ok: Vec<CardId> = searchable(g, p)
        .into_iter()
        .filter(|&c| {
            let d = g.db.get(c);
            d.types.has(Types::ARTIFACT) || d.has_subtype("dragon")
        })
        .collect();
    first_max(&ok, |c| card_worth(g, p, c, false))
}

/// Sacrifice five Treasures: search for an artifact or Dragon card, put it onto the battlefield, shuffle
fn magda_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || !live(g, src) || owner(g, src) != p || g.player(p).treasures < 5 {
        return Ok(vec![]);
    }
    let Some(t) = magda_pick(g, p) else { return Ok(vec![]) };
    let u = 8.0f64.min(2.0 + 0.5 * g.db.get(t).cmc as f64);
    Ok(vec![ability(u, &format!("Magda: {}", g.db.get(t).name), src, magda_go, t.0 as i64)])
}

fn magda_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let t = CardId(arg as u16);
    if !on(g, p, src) || g.player(p).treasures < 5 || !g.player(p).library.contains(&t) {
        return Ok(false);
    }
    // the cost: all five at once, then their sacrifice triggers (a trigger between them could spend a Treasure and
    // leave fewer than five to pay with)
    for _ in 0..5 {
        g.player_mut(p).sac_treasure();
    }
    for _ in 0..5 {
        if !g.hooks.is_empty() {
            crate::engine::hooks::fire_trigger(
                g,
                Event::Sacrifice,
                Call::Sacrifice { p, what: crate::hooks::Sacrificed::Token("Treasure") },
            )?;
        }
    }
    crate::glog!(g, "  {} sacrifices five Treasures: Magda searches for {}", g.player(p).name, g.db.get(t).name);
    if !ability_window(g, p, Some(src), &format!("search for {}", g.db.get(t).name), None, None)? {
        return Ok(true);
    }
    let legal: Vec<CardId> = searchable(g, p)
        .into_iter()
        .filter(|&c| g.db.get(c).types.has(Types::ARTIFACT) || g.db.get(c).has_subtype("dragon"))
        .collect();
    if crate::engine::zones::agent_search(g, p, &legal, 1, "search for an artifact or Dragon card", false)? {
        return Ok(true); // Opposition Agent
    }
    let found = crate::engine::zones::take_found(g, p, t);
    shuffle_library(g, p);
    if found {
        enter(g, p, t, Enter::default())?;
    }
    Ok(true)
}

// ================================================================== The Queen of Dale
/// Recruit: draw a card, then discard a card (the AI's usual discard); if the discarded card is not a land, create a
/// 1/1 white Human Soldier creature token
pub fn recruit(g: &mut Game, p: PlayerId) -> Res {
    draw(g, p, 1, false)?;
    let before = g.player(p).hand.clone();
    discard_worst(g, p, 1)?;
    let gone: Vec<CardId> = before.into_iter().filter(|c| !g.player(p).hand.contains(c)).collect();
    if gone.first().is_some_and(|&c| !g.db.get(c).land) {
        let spec = Tokens {
            color: Some(Colors::from_letters("W")),
            types: vec!["human".into(), "soldier".into()],
            ..Tokens::new(1, 1)
        };
        make_tokens(g, p, spec)?;
    }
    Ok(())
}

/// **The Queen of Dale** ({1}{W}, 2/1): whenever an opponent casts their first noncreature spell each turn, you recruit
fn queen_cast(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    let o = owner(g, src);
    if !live(g, src) || caster == o || g.db.get(c).creature {
        return Ok(());
    }
    let st = g.turn_stamp();
    let earlier = match &g.player(caster).turn_casts {
        Some((s, cs)) if *s == st => cs.iter().filter(|&&x| x != c && !g.db.get(x).creature).count(),
        _ => 0,
    };
    if earlier == 0 && trigger_window(g, o, Some(src), "recruit", None)? {
        recruit(g, o)?;
    }
    Ok(())
}

// ================================================================== Tataru Taru
/// **Tataru Taru** ({1}{W}, 0/3 Dwarf): when it enters, you draw a card (the engine's `draw` tag on the card does
/// that) and target opponent may draw a card (the AI opponent with the least threat draws, if it has a card to draw).
/// Scions' Secretary: whenever an opponent draws a card, if it isn't that player's turn, create a tapped Treasure
/// token (once each turn; `make_artifact_tokens_tapped`, it untaps in its controller's untap step).
fn tataru_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src || !live(g, src) {
        return Ok(());
    }
    let o = owner(g, src);
    let cands = |g: &Game| -> Vec<Tgt> {
        g.opps(o).filter(|&q| choice::player_legal(g, o, q, &|_, _| true)).map(Tgt::Player).collect()
    };
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let slot = Slot::one("Tataru Taru: which opponent may draw a card?", &cands, &legal);
    let ai = |g: &Game| {
        let mut opps = crate::engine::choice::target_opps(g, o);
        opps.retain(|&q| !g.player(q).library.is_empty());
        min_by(&opps, |q| threat(g, o, q)).map(TrigChoice::of_player)
    };
    let what = "target opponent may draw a card";
    let ch = target_window(g, o, Some(src), what, None, &Spec::single(&slot), &ai)?;
    let Some(t) = ch.and_then(|c| c.player(0)) else { return Ok(()) };
    // (the opponent's "may": a person is asked)
    if !crate::human::is_human(g, t) || crate::human::choices::yes_no(g, t, "Tataru Taru: draw a card?")? {
        draw(g, t, 1, false)?;
    }
    Ok(())
}

fn tataru_draw(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = owner(g, src);
    if !live(g, src) || p == o || g.active == Some(p) {
        return Ok(());
    }
    if !once_per_turn(g, o, intern(&format!("scions_{}", src.0))) {
        return Ok(());
    }
    if trigger_window(g, o, Some(src), "create a tapped Treasure", None)? {
        crate::engine::zones::make_artifact_tokens_tapped(g, o, "Treasure", 1, true)?;
    }
    Ok(())
}

// ================================================================== Teferi, Who Slows the Sunset
/// the permanent +1 aims at in one category: a tapped one of ours to untap, else an untapped one of theirs to tap
enum Aim {
    Untap(PermId),
    Tap(PermId),
}

fn aim_perm(
    g: &Game,
    p: PlayerId,
    src: PermId,
    tapping: &[PermId],
    pred: impl Fn(&Game, PermId) -> bool,
    worth: impl Fn(&Game, PermId) -> f64,
) -> Option<(Aim, f64)> {
    let may = |m: PermId| live(g, m) && pred(g, m) && crate::impls::common::may_be_targeted(g, p, src, m);
    let own: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| g.perm(m).tapped && may(m)).collect();
    // one ability: an opposing target only when its ward is paid along with those already aimed at
    let opp: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied().collect::<Vec<_>>())
        .filter(|&m| !g.perm(m).tapped && may(m) && pays_with(g, p, tapping, m))
        .collect();
    let a = max_by(&own, |m| worth(g, m)).map(|m| (Aim::Untap(m), worth(g, m)));
    let b = max_by(&opp, |m| worth(g, m)).map(|m| (Aim::Tap(m), worth(g, m)));
    match (a, b) {
        (Some(x), Some(y)) => Some(if y.1 > x.1 { y } else { x }),
        (x, y) => x.or(y),
    }
}

fn pays_with(g: &Game, p: PlayerId, tapping: &[PermId], m: PermId) -> bool {
    let all: Vec<PermId> = tapping.iter().copied().filter(|&x| x != m).chain([m]).collect();
    crate::engine::ward::pays_all(g, p, &all)
}

fn rock_worth(g: &Game, m: PermId) -> f64 {
    let rock = g.perm(m).cd.is_some_and(|c| g.db.get(c).tags.str(Tag::Rock).is_some());
    if rock { 2.0 } else { 0.3 }
}

/// an aim at an artifact and at a creature, each with its worth, and a land (true: it is tapped, so it untaps)
type TeferiAims = (Option<(Aim, f64)>, Option<(Aim, f64)>, Option<(PermId, bool)>);

/// the three choices of +1 (an artifact, a creature, a land) with what each is worth to the AI
fn teferi_aims(g: &Game, p: PlayerId, src: PermId) -> TeferiAims {
    let mut tapping: Vec<PermId> = vec![];
    let art = aim_perm(g, p, src, &tapping, is_artifact, rock_worth);
    if let Some((Aim::Tap(m), _)) = art {
        tapping.push(m);
    }
    let cre = aim_perm(g, p, src, &tapping, |g, m| g.is_creature(m), |g, m| pval(g, m) / 3.0);
    if let Some((Aim::Tap(m), _)) = cre {
        tapping.push(m);
    }
    let may = |l: PermId| g.perm(l).on_bf && crate::impls::common::may_be_targeted(g, p, src, l);
    let own = g.player(p).lands.iter().copied().find(|&l| g.perm(l).tapped && may(l));
    let opp = g
        .opps(p)
        .flat_map(|q| g.player(q).lands.clone())
        .find(|&l| !g.perm(l).tapped && may(l) && pays_with(g, p, &tapping, l));
    let land = own.map(|l| (l, true)).or(opp.map(|l| (l, false)));
    (art, cre, land)
}

fn teferi_plus_val(g: &Game, p: PlayerId, src: PermId) -> Option<f64> {
    let (a, c, l) = teferi_aims(g, p, src);
    Some(1.0 + a.map_or(0.0, |x| x.1) + c.map_or(0.0, |x| x.1) + l.map_or(0.0, |(_, own)| if own { 1.0 } else { 0.3 }))
}

/// +1: choose up to one target artifact, creature and land; untap the chosen ones you control, tap the chosen ones you
/// don't; you gain 2 life
pub(crate) fn teferi_targets(g: &Game, p: PlayerId, src: PermId) -> Vec<Tgt> {
    let (a, c, l) = teferi_aims(g, p, src);
    let perms = [a, c].into_iter().flatten().map(|x| match x.0 {
        Aim::Untap(m) | Aim::Tap(m) => m,
    });
    perms.chain(l.map(|x| x.0)).map(Tgt::Perm).collect()
}

/// which of the three each of `teferi_targets` is (0 artifact, 1 creature, 2 land), in order
pub(crate) fn teferi_slots(g: &Game, p: PlayerId, src: PermId) -> Vec<i32> {
    let (a, c, l) = teferi_aims(g, p, src);
    [a.map(|_| 0), c.map(|_| 1), l.map(|_| 2)].into_iter().flatten().collect()
}

fn teferi_plus(g: &mut Game, p: PlayerId, src: PermId) -> Res {
    let aimed = g.walker_aim.as_ref().is_some_and(|a| !a.is_empty());
    let ts = super::common::aimed_perms(g, p, |g| {
        teferi_targets(g, p, src)
            .into_iter()
            .filter_map(|t| if let Tgt::Perm(m) = t { Some(m) } else { None })
            .collect()
    });
    if aimed && ts.is_empty() {
        return Ok(()); // every target is gone: nothing, the life included
    }
    // (one that is no longer what it was chosen as is no legal target, CR 608.2b)
    let ts: Vec<PermId> = ts
        .into_iter()
        .filter(|&m| super::common::aim_number(g, m).is_none_or(|k| super::common::teferi_slot_ok(g, k, m)))
        .collect();
    // every ward is settled, then: untap the chosen ones you control, tap the ones you don't
    crate::engine::damage::targeted(g, p, &ts, |g| {
        for &m in &ts {
            g.perm_mut(m).tapped = g.perm(m).owner != p;
        }
        gain(g, p, 2)
    })
}

/// -2: look at the top three cards, one into your hand, the rest on the bottom (the one the deck wants most)
fn teferi_minus_val(g: &Game, p: PlayerId, src: PermId) -> Option<f64> {
    (g.perm(src).loyalty.unwrap_or(0) >= 4 && crate::ai::guards::may_draw_keeping(g, p, 1, 3)).then_some(2.2)
}

fn teferi_minus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let top = crate::ai::topdeck::look(g, p, 3);
    let w: Vec<f64> = top.iter().map(|&x| -crate::ai::topdeck::desire(g, p, x)).collect();
    let mut idx: Vec<usize> = (0..top.len()).collect();
    idx.sort_by(|&a, &b| w[a].partial_cmp(&w[b]).unwrap_or(std::cmp::Ordering::Equal));
    let top: Vec<CardId> = idx.into_iter().map(|i| top[i]).collect();
    let pl = g.player_mut(p);
    if let Some(&x) = top.first() {
        pl.hand.push(x);
        pl.seen.insert(x);
    }
    pl.library.splice(0..0, top.iter().skip(1).copied());
    Ok(())
}

/// -7: the emblem "untap all permanents you control during each opponent's untap step" and "you draw a card during
/// each opponent's draw step". The emblem is recorded but the engine does not act on it (engine-needs-legends2.md),
/// so the AI does not spend 7 loyalty on it (value None).
const TEFERI_EMBLEM: &str = "teferi_sunset";

fn teferi_ult(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    g.player_mut(p).emblems.push(TEFERI_EMBLEM);
    Ok(())
}

static TEFERI: [WalkerAb; 3] = [
    WalkerAb {
        delta: 1,
        label: "untap / tap an artifact, creature and land; gain 2",
        val: teferi_plus_val,
        eff: teferi_plus,
    },
    WalkerAb { delta: -2, label: "look at three, take one", val: teferi_minus_val, eff: teferi_minus },
    WalkerAb { delta: -7, label: "emblem: untap and draw in their steps", val: |_, _, _| None, eff: teferi_ult },
];

// ================================================================== Spider-Woman, Stunning Savior
const SPIDER_WOMAN: &str = "Spider-Woman, Stunning Savior";

/// Venom Blast: artifacts and creatures your opponents control enter tapped (the `enters_tapped` replacement; a
/// Treasure token comes in tapped too).
fn spider_tapped(g: &Game, src: Src, p: PlayerId, m: Option<PermId>) -> bool {
    live(g, src) && p != owner(g, src) && m.is_none_or(|m| m != src && (g.is_creature(m) || is_artifact(g, m)))
}

// ================================================================== Ertai Resurrected
const ERTAI: &str = "Ertai Resurrected";

/// the creature or planeswalker the destroy mode picks: the opponents' best, when it is worth a card to them
fn ertai_target(g: &Game, p: PlayerId) -> Option<PermId> {
    let t = best_opp_nonland(g, p, |g, m| {
        g.is_creature(m) || crate::engine::values::ptypes(g, m).has(Types::PLANESWALKER)
    })?;
    (pval(g, t) >= 3.0).then_some(t)
}

/// the spell or ability the AI's entering Ertai counters: the one meant as it was cast (`aim`), else the most
/// important of the opponents' that is worth a counterspell
fn ertai_counter_pick(g: &Game, o: PlayerId, aim: Option<u32>) -> Option<u32> {
    // (every spell and ability but this enters ability itself: another Ertai spell is a spell like any other)
    let open = |it: &&crate::state::StackItem| !it.countered && Some(it.id) != g.trig_current;
    if let Some(x) = g.stack.iter().find(|x| Some(x.id) == aim).filter(open) {
        return Some(x.id);
    }
    let thr = ai_counter_threshold(g, o);
    g.stack
        .iter()
        .filter(open)
        .filter(|x| x.controller != o && value_seen_by(g, o, x) >= thr)
        .max_by(|a, b| value_seen_by(g, o, a).total_cmp(&value_seen_by(g, o, b)))
        .map(|x| x.id)
}

/// The AI's counter mode: the spell or ability `id` is countered (one that can't be stays), and its controller draws
fn ertai_counter(g: &mut Game, o: PlayerId, m: PermId, id: u32) -> Res {
    if !trigger_window(g, o, Some(m), "counter", Some(5.0))? {
        return Ok(());
    }
    let Some(it) = g.stack.iter().find(|x| x.id == id && !x.countered) else { return Ok(()) }; // (no legal target)
    let (q, spell, what) = (it.controller, it.kind == StackKind::Spell, it.name.clone());
    let c = g.perm(m).cd;
    match c {
        // (the draw is one of `counter_side_effects`)
        Some(c) if spell => return resolve_counter(g, o, c, id),
        _ => {
            if let Some(c) = c {
                g.last_counter = Some(c);
                crate::t6stats::counter_hit(g, o, c, q);
            }
            if let Some(x) = g.stack.iter_mut().find(|x| x.id == id) {
                x.countered = true;
                x.countered_by = c;
            }
            crate::glog!(g, "    {what} is countered (Ertai Resurrected)");
        }
    }
    crate::glog!(g, "    Ertai Resurrected: {} draws a card", g.player(q).name);
    draw(g, q, 1, false)
}

/// **Ertai Resurrected** ({2}{U}{B}, flash 3/2): when it enters, choose up to one: counter target spell, activated
/// ability or triggered ability, its controller draws a card; or destroy another target creature or planeswalker, its
/// controller draws a card. The AI casts it in response like Mystic Snake (the card's `ctr=any` tag, the spell it
/// means is noted on the permanent, `stack::counter_aim`) and takes the counter mode then, and however else it enters when something worth
/// countering is on the stack; otherwise the destroy mode on the opponents' best creature or planeswalker when that is
/// worth 3 or more. Countering an ability is `ertai_answer`.
fn ertai_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src || !live(g, src) {
        return Ok(());
    }
    let o = owner(g, src);
    if crate::human::is_human(g, o) {
        return ertai_person(g, o, m);
    }
    // (each enters ability chooses its own mode: a second one, Panharmonicon's, finds the first's spell countered)
    if let Some(id) = ertai_counter_pick(g, o, counter_aim(g, m)) {
        return ertai_counter(g, o, m, id);
    }
    // the destroy mode: its target is chosen as the trigger goes on the stack, and ward is paid for it
    let walker_or_creature = |g: &Game, x: PermId| {
        x != src && (g.is_creature(x) || crate::engine::values::ptypes(g, x).has(Types::PLANESWALKER))
    };
    let cands = |g: &Game| choice::perms_where(g, o, Some(src), &walker_or_creature);
    let legal =
        |g: &Game, t: Tgt| matches!(t, Tgt::Perm(x) if choice::perm_legal(g, o, Some(src), x, &walker_or_creature));
    let slot = Slot::up_to(1, "Ertai Resurrected: destroy which creature or planeswalker?", &cands, &legal);
    // (nothing worth it is `Some` of nothing: a forced choice would destroy something the AI wants to keep)
    let ai = |g: &Game| Some(ertai_target(g, o).map_or_else(TrigChoice::none, TrigChoice::of_perm));
    let name = "destroy a creature or planeswalker";
    let Some(ch) = target_window(g, o, Some(src), name, Some(5.0), &Spec::single(&slot), &ai)? else {
        return Ok(());
    };
    if let Some(t) = ch.perm(0)
        && (owner(g, t) == o || crate::engine::ward::pay_ward(g, o, t)?)
    {
        let q = owner(g, t);
        apply_removal(g, Some(o), t, "destroy", None)?;
        draw(g, q, 1, false)?;
    }
    Ok(())
}

/// A person's Ertai enters: choose up to one mode: counter a spell or ability on the stack, destroy another creature or
/// planeswalker, or neither. Its controller draws a card.
fn ertai_person(g: &mut Game, o: PlayerId, m: PermId) -> Res {
    let items: Vec<(u32, String)> = g
        .stack
        .iter()
        .rev()
        .filter(|it| !it.countered && Some(it.id) != g.trig_current)
        .map(|it| (it.id, format!("counter {}'s {}", g.player(it.controller).name, it.name)))
        .collect();
    let perms: Vec<PermId> = g
        .players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&t| {
            let x = g.perm(t);
            t != m
                && x.on_bf
                && !x.phased
                && !(x.owner != o && crate::engine::values::untargetable(g, t))
                && (g.is_creature(t) || crate::engine::values::ptypes(g, t).has(Types::PLANESWALKER))
        })
        .collect();
    let mut labels: Vec<String> = items.iter().map(|x| x.1.clone()).collect();
    labels.extend(perms.iter().map(|&t| format!("destroy {} ({}'s)", g.perm(t).name, g.player(owner(g, t)).name)));
    if labels.is_empty() {
        return Ok(()); // nothing to counter and nothing to destroy: nothing to ask
    }
    labels.push("choose neither".into());
    let k = crate::human::choices::choose_one(g, o, "target", "Ertai Resurrected: choose up to one", &labels)?;
    let c = g.perm(m).cd;
    if let Some(&(id, _)) = items.get(k) {
        if !trigger_window(g, o, Some(m), "counter", Some(5.0))? {
            return Ok(());
        }
        let Some(it) = g.stack.iter().find(|x| x.id == id && !x.countered) else { return Ok(()) };
        let q = it.controller;
        if it.kind != StackKind::Spell || crate::engine::stack::counterable(g, it) {
            let what = it.name.clone();
            if let Some(x) = g.stack.iter_mut().find(|x| x.id == id) {
                x.countered = true;
                x.countered_by = c;
            }
            crate::glog!(g, "    {what} is countered (Ertai Resurrected)");
        }
        return draw(g, q, 1, false);
    }
    if let Some(&t) = perms.get(k - items.len()).filter(|_| k >= items.len())
        && trigger_window(g, o, Some(m), &format!("destroy {}", g.perm(t).name), Some(5.0))?
        && g.perm(t).on_bf
    {
        let q = owner(g, t);
        apply_removal(g, Some(o), t, "destroy", None)?;
        draw(g, q, 1, false)?;
    }
    Ok(())
}

/// the AI casts Ertai in its main phase to destroy an opponent's creature or planeswalker worth more than holding it
fn ertai_hand(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || g.active != Some(p) || !g.player(p).hand.contains(&c) || !castable(g, p, c, "hand") {
        return Ok(vec![]);
    }
    let cost = cost_of(g, p, c);
    if !can_pay_price(g, p, c, &cost, false) {
        return Ok(vec![]);
    }
    let Some(t) = ertai_target(g, p).filter(|&t| pval(g, t) >= ERTAI_DESTROY) else { return Ok(vec![]) };
    let label = format!("Ertai Resurrected: destroy {}", g.perm(t).name);
    Ok(vec![plan(pval(g, t) - ERTAI_DESTROY + 0.5, &label, ertai_cast, c.0 as i64)])
}

/// what the destroy mode must be worth before the AI spends its counterspell on it
const ERTAI_DESTROY: f64 = 5.0;

fn ertai_cast(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let cost = cost_of(g, p, c);
    if !g.player(p).hand.contains(&c) || !pay_price(g, p, c, &cost, false)?.ok() {
        return Ok(false);
    }
    cast_card(g, p, c, "hand", Ctx::default())?;
    Ok(true)
}

/// The AI q with Ertai in hand answers an opponent's important ability or trigger on the stack (item `item`): flash
/// in Ertai ({2}{U}{B}) and counter it; the ability's controller draws a card. Written after `partials::answer_ability`
/// (Tishana's Tidebinder); `cardcode::answer_ability` calls it.
/// Returns true if Ertai was cast.
pub fn ertai_answer(g: &mut Game, q: PlayerId, item: u32) -> Res<bool> {
    let Some(it) = g.stack.iter().find(|x| x.id == item).cloned() else { return Ok(false) };
    if it.kind == StackKind::Spell || it.controller == q || it.countered {
        return Ok(false);
    }
    let Some(c) = g.player(q).hand.iter().copied().find(|&x| &*g.db.get(x).name == ERTAI) else { return Ok(false) };
    let cost = cost_of(g, q, c);
    if g.humans.get(q).is_some() || !castable(g, q, c, "hand") || !can_pay_price(g, q, c, &cost, false) {
        return Ok(false);
    }
    if !pay_price(g, q, c, &cost, false)?.ok() {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(q).hand, c);
    crate::glog!(g, "    {} flashes in Ertai Resurrected to counter {}", g.player(q).name, it.name);
    let Some((who, _)) = crate::engine::stack::cast_window(g, q, c, "hand", Ctx::default(), 4.0, vec![])? else {
        return Ok(true);
    };
    g.aim_intent = Some(item); // its enters ability counters it (`ertai_etb`), and its controller draws
    enter(g, who, c, Enter { was_cast: true, orig: (who != q).then_some(q), ..Enter::default() })?;
    Ok(true)
}

// ================================================================== Legolas's Quick Reflexes
const LEGOLAS: &str = "Legolas's Quick Reflexes";

/// the creature Legolas's Quick Reflexes is aimed at when nothing was chosen: p's own, a tapped one first, the most
/// valuable
fn legolas_pick(g: &Game, p: PlayerId) -> Option<PermId> {
    let cs: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| live(g, m) && g.is_creature(m)).collect();
    let tapped: Vec<PermId> = cs.iter().copied().filter(|&m| g.perm(m).tapped).collect();
    max_by(if tapped.is_empty() { &cs } else { &tapped }, |m| pval(g, m))
}

/// the effect: untap target creature; until end of turn it gains reach and hexproof, and "whenever this creature
/// becomes tapped, it deals damage equal to its power to up to one target creature" (`t3_marwyn::on_tapped`). (Split
/// second is the engine's.)
fn legolas_effect(g: &mut Game, t: PermId) {
    g.perm_mut(t).tapped = false;
    eot_kw(g, t, "reach");
    eot_kw(g, t, "hexproof");
    crate::impls::t3_marwyn::legolas_mark(g, t); // "whenever this creature becomes tapped": t3_marwyn::on_tapped
    crate::glog!(g, "    {} untaps, gains reach and hexproof (Legolas's Quick Reflexes)", g.perm(t).name);
}

/// when it resolves (cast by the engine's usual path, or by a person): the chosen creature, else the best of ours
fn legolas_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let t = match ctx.target {
        Some(m) => Some(m).filter(|&m| live(g, m) && g.is_creature(m)),
        None => legolas_pick(g, p),
    };
    if let Some(t) = t {
        legolas_effect(g, t);
    }
    Ok("gy")
}

fn zero_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    0
}

/// `who` casts Legolas's Quick Reflexes from the hand on creature `t` as a response (saving it from removal, or
/// untapping it): {G}, countered like any spell. True if the card was cast. For the engine's response code
/// (engine-needs-legends2.md).
pub fn legolas_cast(g: &mut Game, who: PlayerId, c: CardId, t: PermId) -> Res<bool> {
    if !g.player(who).hand.contains(&c) || !castable(g, who, c, "hand") || !live(g, t) {
        return Ok(false);
    }
    let cost = cost_of(g, who, c);
    if !can_pay_price(g, who, c, &cost, false) || !pay_price(g, who, c, &cost, false)?.ok() {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(who).hand, c);
    crate::glog!(g, "  {} casts {} on {}", g.player(who).name, LEGOLAS, g.perm(t).name);
    let aimed = Ctx { target: Some(t), ..Ctx::default() };
    let Some((by, now)) = cast_window(g, who, c, "hand", aimed, 5.0, vec![])? else { return Ok(true) };
    if let Some(t) = crate::engine::stack::still_aimed(g, by, who, c, &now)
        && live(g, t)
    {
        legolas_effect(g, t);
    }
    g.player_mut(who).gy.push(c);
    Ok(true)
}

// ================================================================== Colossal Skyturtle
const SKYTURTLE: &str = "Colossal Skyturtle";

fn plan(utility: f64, label: &str, f: crate::hooks::PlanFn, arg: i64) -> Opt {
    Opt { utility, label: label.into(), act: Some(Action::Plan { f, arg }) }
}

/// the card the regrow channel returns: the most wanted nonland card in the graveyard worth keeping (40 or more)
fn turtle_regrow_pick(g: &Game, p: PlayerId, turtle: CardId) -> Option<CardId> {
    let cs: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| c != turtle && !g.db.get(c).land).collect();
    let best = first_max(&cs, |c| card_worth(g, p, c, false))?;
    (card_worth(g, p, best, false) >= 40.0).then_some(best)
}

/// **Colossal Skyturtle** ({4}{G}{G}{U}, flying 6/5, ward {2}; the body is the card's data). Channel from the hand:
/// {2}{G}, discard it: return target card from your graveyard to your hand (when the turtle itself can't be cast and a
/// card worth 40+ is there); {1}{U}, discard it: return target creature to its owner's hand (the opponents' best
/// creature when it is worth 5+). Both in a main phase.
fn turtle_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let mut o = vec![];
    // (as `turtle_channel` asks: a card really in hand, not an exiled one held there)
    if post.is_none() || !crate::engine::values::hand_proper(g, p).contains(&c) {
        return Ok(o);
    }
    if can_pay(g, p, 2, "G", false)
        && !can_pay(g, p, 4, "GGU", false)
        && let Some(t) = turtle_regrow_pick(g, p, c)
    {
        let u = (card_worth(g, p, t, false) / 10.0 - 1.5).min(7.0);
        o.push(Opt::uses(
            u,
            format!("channel Colossal Skyturtle: {}", g.db.get(t).name),
            crate::hooks::CardUse::Ability,
            turtle_regrow_go,
            t.0 as i64,
        ));
    }
    if can_pay(g, p, 1, "U", false)
        && let Some(t) = best_opp_creature(g, p, |_, _| true)
        && pval(g, t) >= 5.0
    {
        o.push(Opt::uses(
            pval(g, t) - 2.0,
            "channel Colossal Skyturtle: bounce".into(),
            crate::hooks::CardUse::Ability,
            turtle_bounce_go,
            t.0 as i64,
        ));
    }
    Ok(o)
}

/// pay a channel cost and discard the turtle; false when it can't be done
fn turtle_channel(g: &mut Game, p: PlayerId, c: CardId, generic: u32, pips: &str) -> Res<bool> {
    if !crate::engine::values::hand_proper(g, p).contains(&c)
        || !can_pay(g, p, generic, pips, false)
        || !pay(g, p, generic, pips, false)?.ok()
    {
        return Ok(false);
    }
    crate::engine::zones::channel_discard(g, p, c) // a discard: one event, before the ability
}

pub fn turtle_regrow_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let t = CardId(arg as u16);
    let Some(c) = g.db.id(SKYTURTLE) else { return Ok(false) };
    if !g.player(p).gy.contains(&t) || !turtle_channel(g, p, c, 2, "G")? {
        return Ok(false);
    }
    crate::glog!(g, "  {} channels Colossal Skyturtle: returns {}", g.player(p).name, g.db.get(t).name);
    if ability_window_card(g, p, c, "return a card from the graveyard", None, None)? && g.player(p).gy.contains(&t) {
        remove_card(&mut g.player_mut(p).gy, t);
        g.player_mut(p).hand.push(t);
    }
    Ok(true)
}

fn turtle_bounce_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let t = PermId(arg as u32);
    let Some(c) = g.db.id(SKYTURTLE) else { return Ok(false) };
    if !live(g, t) || !g.is_creature(t) || !turtle_channel(g, p, c, 1, "U")? {
        return Ok(false);
    }
    crate::glog!(g, "  {} channels Colossal Skyturtle: bounces {}", g.player(p).name, g.perm(t).name);
    let mut t = t;
    if ability_window_card(
        g,
        p,
        c,
        "return target creature to its owner's hand",
        None,
        crate::engine::stack::aim(&mut t, crate::engine::stack::rule::creature),
    )? && live(g, t)
    {
        apply_removal(g, Some(p), t, "bounce", None)?;
    }
    Ok(true)
}

// ================================================================== Wan Shi Tong, Librarian
const WAN_SHI_TONG: &str = "Wan Shi Tong, Librarian";

/// The most X the AI can pay for Wan Shi Tong ({X}{U}{U}) with the mana it has
fn wan_x(g: &Game, p: PlayerId, c: CardId) -> i32 {
    crate::ai::brain::max_x(g, p, c, 1, false) // `cost_of_x`: a reducer applies to the generic part with X
}

fn wan_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    0
}

/// **Wan Shi Tong, Librarian** ({X}{U}{U}, flash, flying, vigilance, 1/1): when it enters, X +1/+1 counters, then draw
/// half X rounded down. The engine has no X for creature spells, and a plain cast would be X = 0, so the AI never
/// casts it that way (zero `prio`); at the end of the turn before its own (the flash window) it casts it for all its
/// spare mana, X = mana - 2, when X is 2 or more (`wan_go`, written after Hydroid Krasis).
fn wan_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some() || !castable(g, p, c, "hand") {
        return Ok(vec![]);
    }
    let x = wan_x(g, p, c);
    if x < 2 {
        return Ok(vec![]);
    }
    Ok(vec![plan(1.5 + 0.5 * x as f64, &format!("Wan Shi Tong X={x}"), wan_go, c.0 as i64)])
}

pub fn wan_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let x = wan_x(g, p, c);
    if !g.player(p).hand.contains(&c) || x < 1 || !crate::ai::brain::pay_x(g, p, c, x, 1, false)? {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    let pl = g.player_mut(p);
    pl.cast_names.insert(c);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    crate::glog!(g, "  {} casts Wan Shi Tong for X={}", g.player(p).name, x);
    let aimed = Ctx { x, ..Ctx::default() };
    let Some((who, _)) = crate::engine::stack::cast_window(g, p, c, "hand", aimed, 5.0, vec![])? else {
        return Ok(true);
    };
    let orig = (who != p).then_some(p);
    enter(g, who, c, Enter { was_cast: true, sick: false, orig, x, ..Enter::default() })?; // `wan_etb` does the rest
    Ok(true)
}

/// "When Wan Shi Tong enters, put X +1/+1 counters on him. Then draw half X cards, rounded down." X is what the spell
/// was cast with (0 when it did not enter from a cast)
fn wan_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let x = g.perm(src).data.int(crate::state::DataKey::CastX);
    if m != src || x <= 0 {
        return Ok(());
    }
    let o = owner(g, src);
    if trigger_window(g, o, Some(src), "X +1/+1 counters, then draw half X", Some(4.0))? {
        repl::put_plus(g, src, x as i32);
        draw(g, o, (x / 2) as u32, false)?;
    }
    Ok(())
}

/// --- card-models-2: p searched its library (`tutors::shuffle_library`, the shuffle after a search, as Archivist of
/// Oghma): every Wan Shi Tong of p's opponents has one more search to answer, at the next state checks (`wan_sba`)
pub fn searched(g: &mut Game, p: PlayerId) {
    if g.hooks.is_empty() {
        return;
    }
    let tongs: Vec<PermId> = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| live(g, m) && !g.perm(m).neutered && card_name(g, m) == Some(WAN_SHI_TONG))
        .collect();
    for m in tongs {
        let n = g.perm(m).data.int(crate::state::DataKey::T45Search);
        g.perm_mut(m).data.set(crate::state::DataKey::T45Search, crate::state::Val::Int(n + 1));
    }
}

/// Wan Shi Tong's searches still to answer: a trigger each ("put a +1/+1 counter on Wan Shi Tong and draw a card")
fn wan_sba(g: &mut Game, src: Src) -> Res {
    let n = g.perm(src).data.int(crate::state::DataKey::T45Search);
    if n == 0 {
        return Ok(());
    }
    g.perm_mut(src).data.remove(crate::state::DataKey::T45Search);
    for _ in 0..n {
        if !live(g, src) {
            break;
        }
        let o = owner(g, src);
        if trigger_window(g, o, Some(src), "+1/+1 counter and draw a card", None)? && live(g, src) {
            repl::put_plus(g, src, 1);
            draw(g, o, 1, false)?;
        }
    }
    Ok(())
}

/// Whenever an opponent searches their library, put a +1/+1 counter on Wan Shi Tong and draw a card. The engine has no
/// "searches" event of its own: a direct call (the tests); the games use `searched` and `wan_sba` (card-models-2).
pub fn wan_shi_tong_searched(g: &mut Game, searcher: PlayerId) -> Res {
    let tongs: Vec<PermId> = g
        .opps(searcher)
        .flat_map(|q| g.player(q).perms.clone())
        .filter(|&m| live(g, m) && card_name(g, m) == Some(WAN_SHI_TONG))
        .collect();
    for m in tongs {
        let o = owner(g, m);
        if live(g, m) && trigger_window(g, o, Some(m), "+1/+1 counter and draw a card", None)? {
            repl::put_plus(g, m, 1);
            draw(g, o, 1, false)?;
        }
    }
    Ok(())
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, "The Queen of Dale")?;
    c.cast = Some(queen_cast);
    at_once(c, Event::Cast, false);
    let c = r.card(db, "Tataru Taru")?;
    c.etb = Some(tataru_etb);
    at_once(c, Event::Etb, false);
    c.draw = Some(tataru_draw);
    at_once(c, Event::Draw, false);
    walker(r, db, "Teferi, Who Slows the Sunset", &TEFERI)?;
    let c = r.card(db, WAN_SHI_TONG)?;
    c.etb = Some(wan_etb);
    c.hand_options = Some(wan_options);
    c.prio = Some(wan_prio); // never cast with X = 0
    c.sba = Some(wan_sba); // --- card-models-2: the searches of opponents (`searched`)
    r.card(db, SKYTURTLE)?.hand_options = Some(turtle_options);
    let c = r.card(db, LEGOLAS)?;
    c.resolve = Some(legolas_resolve);
    c.prio = Some(zero_prio); // the AI holds it: only a response uses it (legolas_cast)
    let c = r.card(db, ERTAI)?;
    c.etb = Some(ertai_etb);
    c.hand_options = Some(ertai_hand);
    at_once(c, Event::Etb, true);
    *c = c.enter_trigger(Event::Etb); // its enters trigger, run at once
    let c = r.card(db, SPIDER_WOMAN)?;
    c.enters_tapped = Some(spider_tapped);
    r.creature_pt.push(magda_pt);
    let c = r.card(db, MAGDA)?;
    c.as_enters = Some(magda_as);
    c.mana_tapped = Some(magda_mana);
    c.sba = Some(magda_sba);
    c.attack = Some(magda_attack);
    at_once(c, Event::Attack, false);
    c.options = Some(magda_options);
    Ok(())
}
