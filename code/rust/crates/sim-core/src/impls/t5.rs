//! Python's `cards/impl/t5.py`: the Tier 5 pool decks (Urza, Kinnan, Winota, Zur, Yawgmoth); the combos themselves
//! are `combos.rs`.

use super::common::{WalkerAb, best_opp_nonland, death_value};
use super::partials::{at_once, eot_kw, first_max, first_min, on, remove_card};
use super::t2::{blink, blink_value, etb_again_value};
use crate::cards::{CardDb, Colors, Types};
use crate::engine::cast::{castable, discard_worst};
use crate::engine::choice::{Slot, Spec, Tgt, TrigChoice};
use crate::engine::life::lose_life;
use crate::engine::mana::{Source, Unit, can_pay, pay, total_mana_spell};
use crate::engine::pool::Kind;
use crate::engine::removal::apply_removal;
use crate::engine::repl;
use crate::engine::stack::may_target_window;
use crate::engine::stack::{ability_window, trigger_window};
use crate::engine::tutors::shuffle_only;
use crate::engine::tutors::{card_worth, shuffle_library, tutor, tutor_to_top};
use crate::engine::values::{artifact_perms, epow, etgh, has_type, pval, threat, untargetable};
use crate::engine::zones::take_found;
use crate::engine::zones::{
    Enter, Tokens, die, discard_cards, draw, enter, make_tokens, max_by, mill, minus_counter, searchable,
};
use crate::flow::Res;
use crate::hooks::{Action, Assign, Event, Opt, Registry, Src};
use crate::human::mana::may_pay;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{CopyExc, CopyOf, Ctx, DataKey, Game, PermData, Val};
use crate::sym::Sym;
use crate::tag::Tag;

/// is permanent `m` an artifact: `values::is_artifact_perm`, the one reader, under the name its callers use
pub use crate::engine::values::is_artifact_perm as is_artifact;

// ------------------------------------------------------------------ helpers
fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

/// a permanent's card name ("" for a token without a card)
fn cname(g: &Game, m: PermId) -> &str {
    g.perm(m).cd.map_or("", |c| &g.db.get(c).name)
}

/// `c.bomb or c.pow`
fn bomb_or_pow(g: &Game, c: CardId) -> i32 {
    let d = g.db.get(c);
    if d.bomb != 0 { d.bomb } else { d.pow }
}

fn is_art_card(g: &Game, c: CardId) -> bool {
    g.db.get(c).types.has(Types::ARTIFACT)
}

/// an activated ability of src for the AI's option list
fn ability(utility: f64, label: String, src: PermId, f: crate::hooks::AbilityFn, arg: i64) -> Opt {
    Opt { utility, label, act: Some(Action::Ability { src, f, arg }) }
}

/// the top n cards of p's library, top first (Python's `[p.library.pop() for _ in range(min(n, len))]`)
fn pop_top(g: &mut Game, p: PlayerId, n: usize) -> Vec<CardId> {
    let lib = &mut g.player_mut(p).library;
    let k = n.min(lib.len());
    (0..k).map(|_| lib.pop().unwrap()).collect()
}

/// the rest go to the bottom in a random order (Python's `g.rng.shuffle(top); p.library[:0] = top`)
fn bottom_random(g: &mut Game, p: PlayerId, mut top: Vec<CardId>) {
    g.rng.shuffle(&mut top);
    g.player_mut(p).library.splice(0..0, top);
}

// ======================================================== Urza, Lord High Artificer
/// Construct token (+1/+1 per artifact)
fn urza(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m == src {
        let o = owner(g, src);
        if !trigger_window(g, o, Some(src), "create a Construct", None)? {
            return Ok(());
        }
        let mut data = PermData::default();
        data.set(DataKey::Construct, Val::Bool(true));
        data.set(DataKey::Artifact, Val::Bool(true));
        let spec = Tokens {
            tgh: Some(0),
            color: Some(Colors::from_letters("")),
            types: vec!["construct"],
            data,
            ..Tokens::new(1, 0)
        };
        make_tokens(g, o, spec)?;
    }
    Ok(())
}

/// artifacts tap for U
fn urza_mana(g: &Game, _src: Src, p: PlayerId, u: &[Unit]) -> Vec<Unit> {
    let used: Vec<PermId> = u.iter().filter_map(|w| if let Source::Perm(m) = w.src { Some(m) } else { None }).collect();
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| is_artifact(g, m) && !g.perm(m).tapped && !g.perm(m).phased && !used.contains(&m))
        .filter(|&m| !crate::impls::t45_urza_yawgmoth::orb(g, m)) // --- Tiers 4/5 (urza-yawgmoth): Orbs stay untapped
        .map(|m| Unit::free(Source::Perm(m), Colors::from_letters("U"), 1))
        .collect()
}

/// {5}: shuffle, then play the top card for free
fn urza_five(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let Some(post) = post else { return Ok(vec![]) };
    if !crate::engine::mana::can_pay_tapping(g, p, &[src], 5, "") || !crate::ai::guards::may_draw_keeping(g, p, 1, 5) {
        return Ok(vec![]);
    }
    Ok(vec![ability(if post { 1.5 } else { 0.8 }, "Urza: free card".into(), src, urza_go, 0)])
}

fn urza_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !can_pay(g, p, 5, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 5, "", false)?.ok() {
        return Ok(false);
    }
    urza_top(g, src, p)?;
    Ok(true)
}

/// Urza's {5} once paid (the AI's path and the person's, `human::abilities`): shuffle, then play the top card free
pub fn urza_top(g: &mut Game, src: PermId, p: PlayerId) -> Res {
    crate::engine::stack::ability_run(g, p, Some(src), None, "shuffle, play the top card free", None, None, |g| {
        if g.player(p).library.is_empty() {
            return Ok(());
        }
        shuffle_only(g, p); // not a search: nothing that watches searches sees it
        let c = g.player_mut(p).library.pop().unwrap();
        crate::glog!(g, "  Urza: {} off the top, free", g.db.get(c).name);
        if crate::human::is_human(g, p) {
            // a person plays it (or not) when they like, until end of turn: a permission on the exiled card
            // (`human::triggers_t1::allow_free_play`), so a counterspell can wait for a spell and a land for the main phase
            g.player_mut(p).exile.push(c);
            crate::human::triggers_t1::allow_free_play(g, p, c, p, "Urza");
            return Ok(());
        }
        let d = g.db.get(c);
        if d.land {
            if g.player(p).lands_played < 1 {
                crate::engine::turn::play_land_card(g, p, c, "plays")?;
            } else {
                g.player_mut(p).exile.push(c);
            }
        } else if castable(g, p, c, "exile")
            && !d.tag(Tag::Ctr)
            && !crate::engine::cast::ai_wastes_free_cast(g, p, c)
            && let Some(ctx) = crate::impls::vivi_cards::effect_ctx(g, p, c, None)?
        {
            let lend = |h: &mut Game| {
                // a cost increase is still paid (CR 601.2f, 118.9d)
                if !crate::engine::cast::pay_free(h, p, c, "exile")?.ok() {
                    return Ok(false);
                }
                h.player_mut(p).hand.push(c);
                Ok(true)
            };
            if !crate::engine::cast::cast_held(g, p, c, "hand", "exile", ctx, lend)?.was_cast() {
                g.player_mut(p).exile.push(c);
            }
        } else {
            g.player_mut(p).exile.push(c);
        }
        Ok(())
    })
    .map(|_| ())
}

/// common.TOKEN_PT entry: Urza's Construct gets +1/+1 per artifact its controller has
fn construct_bonus(g: &Game, m: PermId) -> (i32, i32) {
    if g.perm(m).data.truthy(DataKey::Construct) {
        let n = crate::engine::values::artifact_count(g, owner(g, m)) as i32;
        return (n, n);
    }
    (0, 0)
}

/// opponents' artifacts can't activate (mana rocks, Treasures)
fn karn_static(g: &Game, src: Src, p: PlayerId) -> i32 {
    (p != owner(g, src)) as i32
}

/// the Lattice lock: opponents make no mana
fn karn_lattice(g: &Game, src: Src, p: PlayerId) -> i32 {
    let o = owner(g, src);
    (p != o
        && g.lattice_lock == Some(o)
        && g.players.iter().any(|q| q.perms.iter().any(|&m| cname(g, m) == "Mycosynth Lattice"))) as i32
}

/// -2: an artifact card from exile to hand (the wish from outside the game is modeled as from exile)
fn karn_minus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    if let Some(c) = g.player(p).exile.iter().copied().find(|&c| is_art_card(g, c)) {
        let pl = g.player_mut(p);
        pl.exile.take(c);
        pl.hand.push(c);
    }
    Ok(())
}

/// opponents' artifacts can't activate (mana rocks, Treasures); the wish from outside the game is modeled as from
/// exile; the Lattice lock is a combo
pub const KARN: [WalkerAb; 2] = [
    WalkerAb { delta: 1, label: "animate an artifact", val: |_, _, _| Some(1.0), eff: |_, _, _| Ok(()) },
    WalkerAb {
        delta: -2,
        label: "artifact from exile",
        val: |g, p, _| if g.player(p).exile.iter().any(|&c| is_art_card(g, c)) { Some(2.0) } else { None },
        eff: karn_minus,
    },
];
static KARN_ABS: [WalkerAb; 2] = KARN;

/// t5.IC_COMBO_ART: the combo artifacts tutors prefer (rules2's and fixes' tutors read it too)
pub const IC_COMBO_ART: [&str; 6] = [
    "Isochron Scepter",
    "Power Artifact",
    "Basalt Monolith",
    "Grim Monolith",
    "Mycosynth Lattice",
    "Rings of Brighthearth",
];

/// t5._tezz_minus: -X (all its loyalty): an artifact with mana value X or less onto the battlefield
fn tezz_minus(g: &mut Game, p: PlayerId, src: PermId) -> Res {
    let x = g.perm(src).loyalty.unwrap_or(0);
    let art = |g: &Game, c: CardId| is_art_card(g, c) && g.db.get(c).cmc as i32 <= x;
    let pref = ["Isochron Scepter", "Power Artifact", "Basalt Monolith", "Grim Monolith", "Mycosynth Lattice"];
    let got = crate::engine::zones::search_cards(g, p, 1, "Tezzeret: search for an artifact", &art, &mut |g, cs| {
        first_max(cs, |c| (pref.contains(&&*g.db.get(c).name), card_worth(g, p, c, false), g.db.get(c).cmc))
            .into_iter()
            .collect()
    })?;
    for c in got {
        enter(g, p, c, Enter::default())?;
    }
    Ok(())
}

/// +1: untap two artifacts
pub(crate) fn tezz_untap(g: &Game, p: PlayerId) -> Vec<PermId> {
    artifact_perms(g, p).filter(|&m| g.perm(m).tapped).take(2).collect()
}

fn tezz_plus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    for m in super::common::aimed_perms(g, p, |g| tezz_untap(g, p)) {
        g.perm_mut(m).tapped = false;
    }
    Ok(())
}

/// -X uses all its loyalty as X; the ultimate is not used (rules.py adds one: register the whole list there)
pub const TEZZERET: [WalkerAb; 2] = [
    WalkerAb { delta: 1, label: "untap two artifacts", val: |_, _, _| Some(2.0), eff: tezz_plus },
    WalkerAb {
        delta: -2,
        label: "artifact onto the battlefield",
        val: |g, p, src| {
            let l = g.perm(src).loyalty.unwrap_or(0);
            let any = g.player(p).library.iter().any(|&c| is_art_card(g, c) && g.db.get(c).cmc as i32 <= l);
            if any { Some(3.0) } else { None }
        },
        eff: tezz_minus,
    },
];
static TEZZERET_ABS: [WalkerAb; 2] = TEZZERET;

/// +1/+1 counter and can't be blocked whenever another artifact enters under your control
fn kappa(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if owner(g, m) == o && is_artifact(g, m) && m != src {
        if !trigger_window(g, o, Some(src), "a +1/+1 counter, can't be blocked", Some(2.0))? {
            return Ok(());
        }
        repl::put_plus(g, src, 1);
        eot_kw(g, src, "unblockable");
    }
    Ok(())
}

/// Thopter per artifact spell; the sacrifice-for-cards ability is not used
fn sai(g: &mut Game, src: Src, caster: PlayerId, c: CardId) -> Res {
    if caster == owner(g, src)
        && is_art_card(g, c)
        && trigger_window(g, caster, Some(src), "create a 1/1 Thopter", None)?
    {
        let spec =
            Tokens { fly: true, color: Some(Colors::from_letters("")), types: vec!["thopter"], ..Tokens::new(1, 1) };
        for t in make_tokens(g, caster, spec)? {
            let mut data = PermData::default();
            data.set(DataKey::Artifact, Val::Bool(true));
            g.perm_mut(t).data = data;
        }
    }
    Ok(())
}

/// common._tutor_etb for Trophy Mage and Tribute Mage: on entry, search for an artifact of the right mana value
fn mage_tutor(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if m == src && trigger_window(g, o, Some(src), "search for a card", None)? {
        let by = cname(g, src).to_string();
        let cmc = if by == "Trophy Mage" { 3 } else { 2 };
        super::t1::tutor_named(g, o, &|g, c| is_art_card(g, c) && g.db.get(c).cmc == cmc, 1, "hand", &by)?;
    }
    Ok(())
}

/// creatures' mana abilities are off for everyone; other creature activations (Krenko, Kinnan, Yawgmoth) are not
/// blocked
fn totem(_g: &Game, _src: Src, _p: PlayerId) -> i32 {
    1
}

/// X = spare mana; the best artifact onto the battlefield (improvise not used).
/// Not registered: in Python rules2.py's Whir of Invention (its resolve and priority) replaces this one.
#[allow(dead_code)]
fn whir(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let x = ctx.x;
    let art = |g: &Game, y: CardId| is_art_card(g, y) && g.db.get(y).cmc as i32 <= x;
    let prompt = "Whir of Invention: search your library for an artifact card";
    let got = crate::engine::zones::search_cards(g, p, 1, prompt, &art, &mut |g, cs| {
        first_max(cs, |y| (IC_COMBO_ART.contains(&&*g.db.get(y).name), card_worth(g, p, y, false), g.db.get(y).cmc))
            .into_iter()
            .collect()
    })?;
    for y in got {
        enter(g, p, y, Enter::default())?;
    }
    Ok("gy")
}

#[allow(dead_code)]
fn whir_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if total_mana_spell(g, p, _c, false) >= 5 { 55 } else { 0 }
}

/// each player discards their hand and draws as many as the largest hand
fn windfall(g: &mut Game, p: PlayerId, c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let qs: Vec<PlayerId> = g.players.iter().filter(|q| q.alive).map(|q| q.id).collect();
    let n = qs
        .iter()
        .map(|&q| crate::engine::values::hand_count(g, q) as i64 - if q == p { 1 } else { 0 })
        .max()
        .unwrap_or(0);
    for &q in &qs {
        let cards: Vec<CardId> = g.player(q).hand.iter().copied().filter(|&x| x != c).collect();
        discard_cards(g, q, &cards)?;
    }
    for &q in &qs {
        draw(g, q, n.max(0) as u32, false)?;
    }
    Ok("gy")
}

fn windfall_prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    // --- c1b-engines: and (Tier 6) a stuck hand, `partials::t6_refill`; never over a combo piece
    if g.player(p).hand.len() <= 2
        || (super::partials::t6_refill(g, p, c)
            && !g.player(p).hand.iter().any(|&x| x != c && crate::cardcode::is_combo_piece(g, x)))
    {
        50
    } else {
        0
    }
}

// ======================================================== Kinnan, Bonder Prodigy
/// nonland mana sources make one extra
fn kinnan(g: &Game, src: Src, p: PlayerId) -> i32 {
    (p == owner(g, src)) as i32
}

/// {5}{G}{U}: a non-Human creature from the top five onto the battlefield
fn kinnan_act(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let Some(post) = post else { return Ok(vec![]) };
    if !can_pay(g, p, 5, "GU", false) {
        return Ok(vec![]);
    }
    let u = 3.0 + if post { 2.0 } else { 0.0 };
    Ok(vec![ability(u, "Kinnan: dig five".into(), src, kinnan_go, 0)])
}

fn kinnan_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !can_pay(g, p, 5, "GU", false) {
        return Ok(false);
    }
    if !pay(g, p, 5, "GU", false)?.ok() {
        return Ok(false);
    }
    if !ability_window(g, p, Some(src), "look at the top five", None, None)? {
        return Ok(true);
    }
    let mut top = pop_top(g, p, 5);
    let hits: Vec<CardId> =
        top.iter().copied().filter(|&c| g.db.get(c).creature && !g.db.get(c).has_subtype("human")).collect();
    if let Some(c) = first_max(&hits, |c| (bomb_or_pow(g, c), g.db.get(c).cmc)) {
        remove_card(&mut top, c);
        enter(g, p, c, Enter::default())?;
    }
    bottom_random(g, p, top);
    Ok(true)
}

/// the colours among your permanents (by their costs): Bloom Tender makes one mana of each
pub fn bloom_tender_colours(g: &Game, p: PlayerId) -> Colors {
    let mut cols = Colors::NONE;
    for &x in &g.player(p).perms {
        if let Some(c) = g.perm(x).cd {
            cols = cols.union(g.db.get(c).colors);
        }
    }
    cols
}

/// one mana per colour among your permanents
fn bloom_tender(g: &Game, p: PlayerId, _m: PermId) -> u32 {
    bloom_tender_colours(g, p).count().max(1)
}

/// three mana once it has a counter (adapt not activated)
fn incubation(g: &Game, _p: PlayerId, m: PermId) -> u32 {
    if g.perm(m).plus > 0 { 3 } else { 1 }
}

/// untaps your permanents in each other player's untap step ("doesn't untap during your untap step" (Grim Monolith)
/// doesn't stop it here)
fn seedborn(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = owner(g, src);
    if p == o {
        return Ok(());
    }
    for l in g.player(o).lands.clone() {
        g.perm_mut(l).tapped = false;
    }
    for m in g.player(o).perms.clone() {
        g.perm_mut(m).tapped = false;
    }
    Ok(())
}

/// a creature on top of the library: the wish list first, cast at the end of the turn before yours
fn worldly(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    tutor_to_top(g, p, "cre", 0, "Worldly Tutor")?;
    Ok("gy")
}

fn worldly_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    crate::ai::pool::tutor_prio(g, p, "cre", 0)
}

/// X = spare mana, creature onto the battlefield; harmonize not used
fn rhythm(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let x = ctx.x;
    super::t3::put_creature(g, p, |g, y| g.db.get(y).cmc as i32 <= x, true)?;
    Ok("gy")
}

fn rhythm_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if total_mana_spell(g, p, _c, false) >= 5 { 55 } else { 0 }
}

// ======================================================== Winota, Joiner of Forces
/// each non-Human attacker: a Human from the top six onto the battlefield attacking and indestructible (ETBs fire)
fn winota(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if owner(g, src) != p {
        return Ok(vec![]);
    }
    if !atk.iter().any(|&m| !has_type(g, m, "human")) {
        return Ok(vec![]);
    }
    if !trigger_window(g, p, Some(src), "look at the top six for a Human", Some(6.0))? {
        return Ok(vec![]);
    }
    let mut new = vec![];
    let non: Vec<PermId> = atk.iter().copied().filter(|&m| !has_type(g, m, "human")).collect();
    for _a in non {
        let mut top = pop_top(g, p, 6);
        let hum: Vec<CardId> =
            top.iter().copied().filter(|&c| g.db.get(c).creature && g.db.get(c).has_subtype("human")).collect();
        if let Some(c) = first_max(&hum, |c| (bomb_or_pow(g, c), g.db.get(c).cmc)) {
            remove_card(&mut top, c);
            let m = enter(g, p, c, Enter::default())?;
            let x = g.perm_mut(m);
            x.tapped = true;
            x.sick = false;
            eot_kw(g, m, "indestructible");
            new.push(m);
            crate::glog!(g, "    Winota puts {} onto the battlefield attacking", g.db.get(c).name);
        }
        bottom_random(g, p, top);
        if g.over {
            break;
        }
    }
    Ok(new)
}

/// hasty copy of your best nonlegendary creature each turn (sacrificed at end); the infinite loops are combos
pub(crate) fn kiki(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if g.perm(src).tapped || post != Some(false) {
        return Ok(vec![]);
    }
    let cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && g.perm(m).cd.is_some_and(|c| !g.db.get(c).tag(Tag::Leg)) && m != src)
        .collect();
    let Some(t) = max_by(&cands, |m| etb_again_value(g, p, m) as f64 + epow(g, m) as f64 * 0.5) else {
        return Ok(vec![]);
    };
    let u = 1.5 + 0.5 * etb_again_value(g, p, t) as f64 + 0.3 * epow(g, t) as f64;
    Ok(vec![ability(u, format!("Kiki-Jiki copies {}", g.perm(t).name), src, kiki_go, t.0 as i64)])
}

pub(crate) fn kiki_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let t = PermId(arg as u32);
    if g.perm(src).tapped || !on(g, p, t) {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    let label = format!("copy {}", g.perm(t).name);
    let rule = crate::state::AimRule {
        ok: std::sync::Arc::new(move |g: &Game, n| {
            crate::engine::stack::rule::yours(p)(g, n) && !crate::cardcode::is_legendary(g, n)
        }),
        more: false,
        each: false,
        any: false,
        numbered: None,
    };
    let aimed = [crate::human::Target::Perm(t)];
    crate::engine::stack::ability_run_at(g, p, Some(src), None, &label, None, &aimed, rule, |g, ts, is_copy| {
        let Some(&crate::human::Target::Perm(mut t)) = ts.first() else { return Ok(()) };
        // a copy of the ability may take a new target: the person's choice
        if is_copy && crate::human::is_human(g, p) {
            let cs: Vec<PermId> = g
                .player(p)
                .perms
                .iter()
                .copied()
                .filter(|&c| g.is_creature(c) && !crate::cardcode::is_legendary(g, c))
                .collect();
            let prompt = "The copy of Kiki-Jiki's ability: copy which creature?";
            if let Some(x) = crate::human::cards::pick_perm(g, p, "target", prompt, &cs, Some("keep the target"))? {
                t = x;
            }
        }
        if !on(g, p, t) {
            return Ok(());
        }
        if let Some(c) = crate::engine::zones::enter_copy_of(g, p, t, None)? {
            let x = g.perm_mut(c);
            x.sick = false;
            x.temp = true;
        }
        Ok(())
    })?;

    Ok(true)
}

/// blinks your best ETB permanent (Kiki loop is a combo). A person picks any other permanent they control, lands and
/// tokens included (a token is exiled for good), or none.
fn felidar(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    let human = crate::human::is_human(g, o);
    // the AI's blinks (the loop is a combo, not a value blink)
    let worth = |g: &Game| -> Vec<PermId> {
        g.player(o)
            .perms
            .iter()
            .copied()
            .filter(|&x| {
                x != src
                    && !g.perm(x).token
                    && g.perm(x).cd.is_some()
                    && blink_value(g, o, x) > 0
                    && !["Felidar Guardian", "Restoration Angel"].contains(&cname(g, x))
                    && !crate::engine::values::protected_from(g, x, crate::engine::values::colors_of(g, src))
            })
            .collect()
    };
    if !human && worth(g).is_empty() {
        return Ok(());
    }
    let cands = |g: &Game| -> Vec<Tgt> {
        let mine = super::yoshimaru_p7::targets_from(g, o, src, |g, x| x != src && g.perm(x).owner == o);
        mine.into_iter().map(Tgt::Perm).collect()
    };
    let legal = |g: &Game, t: Tgt| cands(g).contains(&t);
    let slot = Slot::one("Felidar Guardian: exile which of your permanents, then return it?", &cands, &legal);
    let ai = |g: &Game| {
        let best = max_by(&worth(g), |x| blink_value(g, o, x) as f64);
        Some(best.map_or_else(TrigChoice::none, |x| TrigChoice::of(Tgt::Perm(x))))
    };
    let may = "Felidar Guardian: exile it, then return it?";
    let spec = Spec::single(&slot);
    let Some(ch) = may_target_window(g, o, Some(src), "blink a permanent", None, &spec, &ai, may)? else {
        return Ok(());
    };
    let Some(t) = ch.perm(0) else { return Ok(()) };
    if human {
        crate::human::cards::blink(g, o, t)?;
    } else {
        blink(g, o, t)?;
    }
    Ok(())
}

/// "gain control of target permanent until end of turn. Untap that permanent. It gains haste": the target chosen as it
/// goes on the stack. The AI's is the best opposing creature worth at least 3, not a commander; else it takes none
fn conscripts(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    let any = |_: &Game, _: PermId| true;
    crate::impls::common::theft_target_window(g, src, o, "gain control of target permanent", &any)
}

/// the defending player reveals the top card: a land goes to their hand
fn guide(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], d: PlayerId) -> Res<Vec<PermId>> {
    let top_land = |g: &Game| g.player(d).library.last().is_some_and(|&c| g.db.get(c).land);
    if atk.contains(&src)
        && top_land(g)
        && trigger_window(g, p, Some(src), "defending player reveals the top card", Some(2.0))?
        && top_land(g)
    {
        let pl = g.player_mut(d);
        let c = pl.library.pop().unwrap();
        pl.hand.push(c);
    }
    Ok(vec![])
}

/// destroys an artifact/enchantment on entry; the draw ability is not used
fn loran(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    // practice mode: the person picks the artifact or enchantment ("up to one": they may pick none), after the
    // trigger's window, like Perigee Beckoner (2026-11-04, Y'shtola's Loran)
    if g.humans.get(o).is_some() {
        let cands = |g: &Game| -> Vec<PermId> {
            g.players
                .iter()
                .filter(|q| q.alive)
                .flat_map(|q| q.perms.iter().copied())
                .filter(|&x| {
                    g.perm(x).cd.is_some_and(|c| {
                        g.db.get(c).types.has(Types::ARTIFACT) || g.db.get(c).types.has(Types::ENCHANTMENT)
                    }) && !g.perm(x).phased
                        && !(g.perm(x).owner != o && crate::engine::values::untargetable(g, x))
                })
                .collect()
        };
        if cands(g).is_empty() || !trigger_window(g, o, Some(src), "destroy an artifact or enchantment", Some(5.0))? {
            return Ok(());
        }
        let cs = cands(g);
        let t = crate::human::cards::pick_perm(
            g,
            o,
            "target",
            "Loran of the Third Path: destroy which artifact or enchantment?",
            &cs,
            Some("none"),
        )?;
        if let Some(t) = t.filter(|&t| g.perm(t).on_bf) {
            apply_removal(g, Some(o), t, "destroy", None)?;
        }
        return Ok(());
    }
    let t = best_opp_nonland(g, o, |x| {
        crate::engine::values::ptypes(g, x).has(Types::union(Types::ARTIFACT, Types::ENCHANTMENT))
    });
    let Some(t) = t else { return Ok(()) };
    if pval(g, t) < 2.0 {
        return Ok(());
    }
    let label = format!("destroy {}", g.perm(t).name);
    if !trigger_window(g, o, Some(src), &label, Some(5.0))? || !g.perm(t).on_bf {
        return Ok(());
    }
    apply_removal(g, Some(o), t, "destroy", None)
}

// ======================================================== Zur the Enchanter
const ZUR_PREF: [&str; 11] = [
    "Necropotence",
    "Ethereal Armor",
    "Empyrial Armor",
    "Ghostly Prison",
    "Propaganda",
    "Solitary Confinement",
    "Rest in Peace",
    "Mystic Remora",
    "Oblivion Ring",
    "Aura of Silence",
    "Copy Enchantment",
];

/// Where an Aura that Zur puts onto the battlefield goes (Oracle: "put it onto the battlefield", so it is attached to
/// something it could legally enchant). `Some(host)`: attach it there (`None` inside: not an Aura, or the Aura's own
/// enter hook picks); the outer `None`: no legal object, so the AI leaves it in the library. Zur itself (the
/// commander) for an Aura that goes on your own creature, as before; an opponent's best creature for an Aura whose
/// registry target is "opp" (Arrest and the lock Auras); an Aura with its own host picker keeps it. The AI used to
/// put every Aura on Zur.
fn zur_host(g: &Game, p: PlayerId, src: PermId, c: CardId) -> Option<Option<PermId>> {
    if !g.db.get(c).has_subtype("aura") {
        return Some(None);
    }
    let Some(spec) = g.registry.get(c).and_then(|i| i.aura) else { return Some(Some(src)) };
    if spec.host_pick.is_some() {
        return Some(None);
    }
    let zur_ok = spec.host_ok.is_none_or(|ok| ok(g, p, src));
    match spec.target {
        "own" => {
            if zur_ok {
                Some(Some(src))
            } else {
                super::common::own_host(g, p, spec, None).map(Some)
            }
        }
        "opp" => {
            let theirs: Vec<PermId> = g
                .opps(p)
                .flat_map(|q| g.player(q).perms.iter().copied())
                .filter(|&m| g.is_creature(m) && !g.perm(m).phased && !untargetable(g, m))
                .collect();
            first_max(&theirs, |m| pval(g, m)).map(Some)
        }
        _ => zur_ok.then_some(Some(src)).or_else(|| super::common::own_host(g, p, spec, None).map(Some)),
    }
}

/// attacks: an enchantment with MV 3 or less onto the battlefield (Necropotence and armor Auras on Zur first)
fn zur(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if !atk.contains(&src) {
        return Ok(vec![]);
    }
    let have = |g: &Game| -> Vec<CardId> { g.player(p).perms.iter().filter_map(|&m| g.perm(m).cd).collect() };
    let fits = |g: &Game, c: CardId, have: &[CardId]| {
        let d = g.db.get(c);
        d.types.has(Types::ENCHANTMENT) && d.cmc <= 3 && !have.contains(&c)
    };
    let h = have(g);
    if !searchable(g, p).into_iter().any(|c| fits(g, c, &h)) {
        return Ok(vec![]);
    }
    if !trigger_window(g, p, Some(src), "search for an enchantment", Some(5.0))? {
        return Ok(vec![]);
    }
    if crate::human::is_human(g, p) {
        // practice mode: "you may search your library for an enchantment card with mana value 3 or less": the person
        // searches, and picks the creature an Aura enchants
        let h = have(g);
        let got = crate::human::choices::search(
            g,
            p,
            &|g: &Game, c: CardId| fits(g, c, &h),
            1,
            "Zur the Enchanter: search for an enchantment card with mana value 3 or less",
            true,
        )?;
        let Some(&c) = got.first() else { return Ok(vec![]) };
        let own_aura = g.db.get(c).has_subtype("aura")
            && g.registry.get(c).and_then(|i| i.aura).is_some_and(|a| a.target == "own");
        // an Aura for your own creature defaults to Zur; any other Aura asks (Aura enter hook) where it goes
        g.attach_to = if own_aura { Some(src) } else { None };
        if own_aura {
            let mine: Vec<PermId> = g
                .player(p)
                .perms
                .iter()
                .copied()
                .filter(|&m| g.perm(m).on_bf && !g.perm(m).phased && g.is_creature(m))
                .collect();
            let prompt = format!("Zur the Enchanter: which creature does {} enchant?", g.db.get(c).name);
            if let Some(to) = crate::human::gaps_t2::pick_target(g, p, &mine, &prompt, None)? {
                g.attach_to = Some(to);
            }
        }
        let r = enter(g, p, c, Enter::default());
        g.attach_to = None;
        r?;
        crate::glog!(g, "    Zur fetches {}", g.db.get(c).name);
        return Ok(vec![]);
    }
    let h = have(g);
    let legal: Vec<CardId> = searchable(g, p).into_iter().filter(|&c| fits(g, c, &h)).collect();
    if crate::engine::zones::agent_search(g, p, &legal, 1, "Zur: search for an enchantment card", false)? {
        return Ok(vec![]);
    }
    let cs: Vec<CardId> = searchable(g, p)
        .into_iter()
        .filter(|&c| {
            fits(g, c, &h)
                && !(g.db.get(c).tag(Tag::Necro) && crate::ai::decks::necro_prio(g, p, c) == 0)
                && zur_host(g, p, src, c).is_some()
        })
        .collect();
    let Some(c) = first_min(&cs, |c| {
        let name = &*g.db.get(c).name;
        (ZUR_PREF.iter().position(|&n| n == name).unwrap_or(99), -card_worth(g, p, c, false))
    }) else {
        shuffle_library(g, p);
        return Ok(vec![]);
    };
    let found = take_found(g, p, c);
    shuffle_library(g, p);
    if !found {
        return Ok(vec![]);
    }
    let host = zur_host(g, p, src, c).flatten();
    g.attach_to = host;
    // a lock Aura (Arrest ...) has no enter hook of its own that honours `attach_to`: its removal code picks a target
    // when it is cast and does nothing when it is put onto the battlefield (`aura_put`, "placed by Zur"), so Zur
    // attaches it
    let lock = host.is_some() && super::zur::lock_kind(&g.db.get(c).name).is_some();
    g.aura_put = lock;
    let r = enter(g, p, c, Enter::default());
    g.aura_put = false;
    g.attach_to = None;
    let a = r?;
    if lock && let Some(h) = host {
        super::zur::lock_attach(g, a, h)?;
    }
    crate::glog!(g, "    Zur fetches {}", g.db.get(c).name);
    Ok(vec![])
}

/// prevent all damage to you
fn conf_dmg(g: &Game, src: Src, p: PlayerId) -> bool {
    p == owner(g, src)
}

/// you have shroud
fn conf_shroud(g: &Game, src: Src, p: PlayerId) -> bool {
    p == owner(g, src)
}

/// skip your draw step
fn conf_draw(g: &Game, src: Src, p: PlayerId) -> i32 {
    (p == owner(g, src)) as i32
}

/// upkeep: sacrifice it unless you discard a card
fn conf_up(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "sacrifice unless you discard", None)? || !on(g, p, src) {
        return Ok(());
    }
    let discards = !g.player(p).hand.is_empty()
        && (!crate::human::is_human(g, p)
            || crate::human::choices::yes_no(g, p, &format!("Discard a card to keep {}?", g.perm(src).name))?);
    if discards { discard_worst(g, p, 1) } else { die(g, src, "sac") }
}

/// opponents' extra draws become yours
fn thief(g: &Game, src: Src, p: PlayerId) -> bool {
    p != owner(g, src)
}

/// enters as a copy of the best enchantment on the battlefield (the `enter_copy` slot)
fn copy_ench(g: &mut Game, _p: PlayerId, _c: CardId) -> Option<CopyOf> {
    let cs: Vec<PermId> = g
        .players
        .iter()
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&x| {
            g.perm(x).cd.is_some_and(|c| {
                let d = g.db.get(c);
                d.types.has(Types::ENCHANTMENT) && !d.has_subtype("aura")
            })
        })
        .collect();
    let best = max_by(&cs, |x| pval(g, x) + if cname(g, x) == "Necropotence" { 3.0 } else { 0.0 })?;
    Some(CopyOf { cd: g.perm(best).cd?, exc: CopyExc::default() })
}

/// +1: mill two (the opponent with the most cards), draw
fn jace_plus(g: &mut Game, p: PlayerId, _src: PermId) -> Res {
    let opps = crate::engine::choice::target_opps(g, p);
    let q = if opps.is_empty() { p } else { max_by(&opps, |q| g.player(q).library.len() as f64).unwrap() };
    mill(g, q, 2)?;
    draw(g, p, 1, false)
}

/// drawing from an empty library wins (with Consultation / Pact that is a combo); the -8 is not used (rules.py adds
/// one: register the whole list there)
pub const JACE_WOM: [WalkerAb; 1] =
    [WalkerAb { delta: 1, label: "mill two, draw", val: |_, _, _| Some(2.5), eff: jace_plus }];
static JACE_WOM_ABS: [WalkerAb; 1] = JACE_WOM;

// ======================================================== Yawgmoth, Thran Physician
fn undying_card(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| g.db.get(c).kws.iter().any(|k| &**k == "undying"))
}

/// Yawgmoth's fodder: tokens, cheap creatures, and undying creatures without their counter
fn yawg_fodder(g: &Game, src: PermId, m: PermId) -> bool {
    g.is_creature(m)
        && m != src
        && !g.perm(m).is_cmd
        && (g.perm(m).token || pval(g, m) < 2.0 || undying_card(g, m) && g.perm(m).plus <= 0)
}

fn opp_creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.opps(p).flat_map(|q| g.player(q).perms.iter().copied()).filter(|&m| g.is_creature(m)).collect()
}

/// pay 1 life, sacrifice: -1/-1 counter on an X/1 (tokens included) and draw, in your main phase; BB discard:
/// proliferate (the undying loop is a combo); protection from Humans not modeled
pub fn yawg(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() {
        return Ok(vec![]);
    }
    let mut out = vec![];
    let fod: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| yawg_fodder(g, src, m)).collect();
    let oc = opp_creatures(g, p);
    let tgt: Vec<PermId> =
        oc.iter().copied().filter(|&m| etgh(g, m) <= 1 && pval(g, m) >= 2.0 && !untargetable(g, m)).collect();
    let swarm: Vec<PermId> =
        oc.iter().copied().filter(|&m| etgh(g, m) <= 1 && epow(g, m) >= 1 && !untargetable(g, m)).collect();
    let dv = death_value(g, p, None);
    if !fod.is_empty()
        && g.player(p).life > 8
        && (!tgt.is_empty() || !swarm.is_empty() || dv >= 2.0 || g.player(p).hand.len() <= 2)
    {
        let m = first_min(&fod, |x| (!undying_card(g, x), pval(g, x))).unwrap();
        let kill = if !tgt.is_empty() {
            1.5
        } else if !swarm.is_empty() {
            0.4 + 0.3 * swarm.iter().map(|&x| epow(g, x)).max().unwrap() as f64 // an X/1 attacker (a Goblin token)
        } else {
            0.0
        };
        let label = format!("Yawgmoth: sacrifice {}", g.perm(m).name);
        out.push(ability(1.5 + dv / 2.0 + kill, label, src, yawg_go, m.0 as i64));
    }
    let counters = g.player(p).perms.iter().any(|&m| g.perm(m).plus > 0 || g.perm(m).loyalty.is_some_and(|l| l != 0));
    if can_pay(g, p, 0, "BB", false) && !g.player(p).hand.is_empty() && counters && post == Some(true) {
        out.push(ability(1.0, "Yawgmoth: proliferate".into(), src, yawg_prol, 0));
    }
    Ok(out)
}

fn yawg_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let m = PermId(arg as u32);
    if !on(g, p, m) || g.player(p).life <= 8 {
        return Ok(false);
    }
    lose_life(g, p, 1, Some(p), "other", None)?;
    die(g, m, "sac")?;
    // "up to one target creature", chosen as it is activated and checked again as it resolves
    let t: Vec<PermId> = opp_creatures(g, p).into_iter().filter(|&x| etgh(g, x) <= 1 && !untargetable(g, x)).collect();
    let mut aim = first_max(&t, |x| (pval(g, x), epow(g, x)));
    if !ability_window(
        g,
        p,
        Some(src),
        "a -1/-1 counter, draw a card",
        None,
        aim.as_mut().and_then(|t| crate::engine::stack::aim(t, crate::engine::stack::rule::creature)),
    )? {
        return Ok(true);
    }
    if let Some(x) = aim {
        if !g.perm(x).on_bf || g.perm(x).phased || !g.is_creature(x) || untargetable(g, x) {
            return Ok(true); // its only target is gone: no draw either
        }
        minus_counter(g, x, 1);
        crate::impls::bites::crime(g, p)?; // --- Tiers 4/5 (urza-yawgmoth): an opposing target (Forsaken Miner)
        if etgh(g, x) <= 0 {
            die(g, x, "sba")?;
        }
    }
    draw(g, p, 1, false)?;
    Ok(true)
}

fn yawg_prol(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !can_pay(g, p, 0, "BB", false) || g.player(p).hand.is_empty() {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_leaving_a_card(g, p, 0, "BB")? {
        return Ok(false);
    }
    discard_worst(g, p, 1)?;
    if ability_window(g, p, Some(src), "proliferate", None, None)? {
        crate::impls::common::proliferate(g, p, 1)?;
    }
    Ok(true)
}

/// at instant speed, after blockers: pay 1 life and sacrifice fodder to put a -1/-1 counter on each unblocked X/1
/// attacker (a Goblin token), drawing a card each time; while the fodder lasts and life stays above 8
pub fn yawg_defend(g: &mut Game, src: Src, d: PlayerId, p: PlayerId, atk: &[PermId], assign: &mut Assign) -> Res {
    if owner(g, src) != d || !on(g, d, src) {
        return Ok(());
    }
    while g.player(d).life > 8 {
        let tgt: Vec<PermId> = atk
            .iter()
            .copied()
            .filter(|&a| {
                on(g, p, a)
                    && !assign.iter().any(|&(x, _)| x == a)
                    && g.is_creature(a)
                    && etgh(g, a) <= 1
                    && epow(g, a) >= 1
                    && !untargetable(g, a)
            })
            .collect();
        let fod: Vec<PermId> = g
            .player(d)
            .perms
            .iter()
            .copied()
            .filter(|&m| yawg_fodder(g, src, m) && !assign.iter().any(|&(_, b)| b == m))
            .collect();
        if tgt.is_empty() || fod.is_empty() {
            return Ok(());
        }
        let m = first_min(&fod, |x| (!undying_card(g, x), pval(g, x))).unwrap();
        let x = first_max(&tgt, |a| (epow(g, a), pval(g, a))).unwrap();
        crate::glog!(
            g,
            "    {} sacrifices {} to Yawgmoth: -1/-1 counter on attacking {}",
            g.player(d).name,
            g.perm(m).name,
            g.perm(x).name
        );
        lose_life(g, d, 1, Some(d), "other", None)?;
        die(g, m, "sac")?;
        if on(g, p, x) && minus_counter(g, x, 1) && etgh(g, x) <= 0 {
            die(g, x, "sba")?;
        }
        draw(g, d, 1, false)?;
        if g.over || !g.player(d).alive {
            return Ok(());
        }
    }
    Ok(())
}

/// shadow; returns for B when another creature of yours dies
fn traitor(g: &mut Game, c: CardId, p: PlayerId, _m: PermId) -> Res {
    if g.player(p).gy.contains(&c)
        && may_pay(g, p, &[(0, "B")], "Nether Traitor, return it")?.is_some()
        && g.player(p).gy.contains(&c)
    {
        remove_card(&mut g.player_mut(p).gy, c);
        enter(g, p, c, Enter::default())?;
    }
    Ok(())
}

/// tutor to hand (bargain free-cast not used).
/// Not registered: in Python rules2.py's Beseech the Mirror (its resolve and priority) replaces this one.
#[allow(dead_code)]
fn beseech(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    tutor(g, p, "any", "Beseech the Mirror")?;
    Ok("gy")
}

/// tutor, then the most threatening opponent gets it (they don't use it back).
/// Not registered: in Python rules2.py's options hook replaces this one.
#[allow(dead_code)]
fn wishclaw(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none()
        || g.perm(src).tapped
        || !crate::engine::mana::can_pay_tapping(g, p, &[src], 1, "")
        || g.active != Some(p)
    {
        return Ok(vec![]);
    }
    Ok(vec![ability(3.5, "Wishclaw Talisman".into(), src, wishclaw_go, 0)])
}

#[allow(dead_code)]
fn wishclaw_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if g.perm(src).tapped || !can_pay(g, p, 1, "", false) {
        return Ok(false);
    }
    if !crate::engine::reserve::pay_tapping(g, p, &[src], 1, "")? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    if !ability_window(g, p, Some(src), "search for a card", Some(7.0), None)? {
        return Ok(true);
    }
    tutor(g, p, "any", "Wishclaw Talisman")?;
    let opps: Vec<PlayerId> = g.opps(p).collect();
    let opp = max_by(&opps, |q| threat(g, p, q)).unwrap();
    crate::impls::kr_weaponry::control_changed(g, src);
    g.player_mut(p).perms.retain(|&x| x != src);
    g.perm_mut(src).owner = opp;
    g.player_mut(opp).perms.push(src);
    g.bf_ver += 1;
    Ok(true)
}

/// adds BBB (BBBBB with threshold) when mana is short
fn cabal(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let n = if g.player(p).gy.len() >= 7 { 5 } else { 3 };
    g.player_mut(p).mana.add(Kind::B, n); // {B}{B}{B}: black mana, never {U}
    Ok("gy")
}

fn zero_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    0
}

// ======================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    // Urza, Lord High Artificer
    let c = r.card(db, "Urza, Lord High Artificer")?;
    c.etb = Some(urza);
    c.as_enters = Some(super::partials::selfpt_as); // the Construct's size rule is a static
    c.extra_mana = Some(urza_mana);
    c.options = Some(urza_five);
    r.token_pt.push(construct_bonus);
    let c = r.card(db, "Karn, the Great Creator")?;
    c.no_artifact_mana = Some(karn_static);
    c.mana_lock = Some(karn_lattice);
    super::common::walker(r, db, "Karn, the Great Creator", &KARN_ABS)?;
    super::common::walker(r, db, "Tezzeret the Seeker", &TEZZERET_ABS)?;
    r.card(db, "Kappa Cannoneer")?.etb = Some(kappa);
    r.card(db, "Sai, Master Thopterist")?.cast = Some(sai);
    // common._tutor_etb (t1.rs's tutor_pred has their TUTOR_PRED entries)
    r.card(db, "Trophy Mage")?.etb = Some(mage_tutor);
    r.card(db, "Tribute Mage")?.etb = Some(mage_tutor);
    r.card(db, "Cursed Totem")?.no_creature_mana = Some(totem);
    // Whir of Invention: rules2's resolve and priority replace t5's (whir, whir_prio)
    let c = r.card(db, "Windfall")?;
    c.resolve = Some(windfall);
    c.prio = Some(windfall_prio);
    // Kinnan, Bonder Prodigy
    let c = r.card(db, "Kinnan, Bonder Prodigy")?;
    c.nonland_mana_bonus = Some(kinnan);
    c.options = Some(kinnan_act);
    r.card(db, "Bloom Tender")?.dyn_mana_perm = Some(bloom_tender);
    r.card(db, "Incubation Druid")?.dyn_mana_perm = Some(incubation);
    let c = r.card(db, "Seedborn Muse")?;
    c.upkeep = Some(seedborn);
    at_once(c, Event::Upkeep, true);
    let c = r.card(db, "Worldly Tutor")?;
    c.resolve = Some(worldly);
    c.prio = Some(worldly_prio);
    let c = r.card(db, "Nature's Rhythm")?;
    c.resolve = Some(rhythm);
    c.prio = Some(rhythm_prio);
    // Winota, Joiner of Forces
    r.card(db, "Winota, Joiner of Forces")?.attack = Some(winota);
    r.card(db, "Kiki-Jiki, Mirror Breaker")?.options = Some(kiki);
    r.card(db, "Felidar Guardian")?.etb = Some(felidar);
    r.card(db, "Zealous Conscripts")?.etb = Some(conscripts);
    r.card(db, "Goblin Guide")?.attack = Some(guide);
    r.card(db, "Loran of the Third Path")?.etb = Some(loran);
    // Zur the Enchanter
    r.card(db, "Zur the Enchanter")?.attack = Some(zur);
    let c = r.card(db, "Solitary Confinement")?;
    c.prevent_damage = Some(conf_dmg);
    c.player_shroud = Some(conf_shroud);
    c.skip_draw = Some(conf_draw);
    c.upkeep = Some(conf_up);
    r.card(db, "Notion Thief")?.steal_draw = Some(thief);
    let c = r.card(db, "Copy Enchantment")?;
    c.enter_copy = Some(copy_ench);
    super::common::walker(r, db, "Jace, Wielder of Mysteries", &JACE_WOM_ABS)?;
    // Yawgmoth, Thran Physician
    let c = r.card(db, "Yawgmoth, Thran Physician")?;
    c.options = Some(yawg);
    c.defend = Some(yawg_defend);
    r.card(db, "Nether Traitor")?.gy_dies = Some(traitor);
    // Beseech the Mirror: rules2's resolve and priority replace t5's (beseech); Wishclaw Talisman: rules2's options
    // hook replaces t5's (wishclaw)
    let c = r.card(db, "Cabal Ritual")?;
    c.resolve = Some(cabal);
    c.prio = Some(zero_prio);
    Ok(())
}
