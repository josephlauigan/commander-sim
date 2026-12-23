//! The Eldrazi core of the molecule_man deck (E1a): annihilator, the graveyard shuffle, three cast triggers, Ulamog's Crusher's
//! attack requirement and Darksteel Colossus. Oracle text (data/scryfall_cache.json):
//!
//! - **Ulamog, the Infinite Gyre** ({11}, 10/10, legendary): "When you cast this spell, destroy target permanent.
//!   Indestructible. Annihilator 4. When Ulamog is put into a graveyard from anywhere, its owner shuffles their graveyard
//!   into their library."
//! - **Kozilek, Butcher of Truth** ({10}, 12/12, legendary): "When you cast this spell, draw four cards. Annihilator 4.
//!   When Kozilek is put into a graveyard from anywhere, its owner shuffles their graveyard into their library."
//! - **Ulamog's Crusher** ({8}, 8/8): "Annihilator 2. This creature attacks each combat if able."
//! - **Artisan of Kozilek** ({9}, 10/9): "When you cast this spell, you may return target creature card from your graveyard
//!   to the battlefield. Annihilator 2."
//! - **Kozilek, the Great Distortion** ({8}{C}{C}, 12/12, menace, legendary): "When you cast this spell, if you have fewer
//!   than seven cards in hand, draw cards equal to the difference. Menace. Discard a card with mana value X: Counter target
//!   spell with mana value X." It is a creature cast normally, not a counterspell; the counter is its activated ability
//!   (`distort`; a person activates it from the battlefield, the AI in `distortion_respond`). X counts on the stack.
//! - **Darksteel Colossus** ({11}, 11/11 trample, indestructible): "If Darksteel Colossus would be put into a graveyard
//!   from anywhere, reveal Darksteel Colossus and shuffle it into its owner's library instead."
//!
//! Four things are generic:
//!
//! - **Annihilator N** is the tag `annihilator=N` (`Tag::Annihilator`, set by `add_tags` in data/card_overrides.toml); every
//!   card that has it gets the queued `attack` hook `annihilator_attack` in `register`. "Whenever this creature attacks,
//!   defending player sacrifices N permanents of their choice" is one trigger that goes in the attack batch with the
//!   attacker's other attack triggers (a person orders them; Isshin repeats it), and its window comes first
//!   (`trigger_window`), so the hook is pure up to it: the defender, N and the permanents are read as it resolves
//!   (CR 603.3, 702.86a). Each attacker's defending player is the player it attacks (`Game::atk_targets`: the controller of
//!   the planeswalker it attacks, CR 508.5a). The sacrifice is one event (`ward::sacrifice_all`: one held batch, so a dies
//!   trigger waits for the last of the N, and a Blood Artist or Zulaport Cutthroat counts last). Lands, Treasure, Food, Clue
//!   and Blood tokens and a commander can all be sacrificed; with N or fewer permanents all of them go and nobody is asked.
//!   A person defending chooses each one (`human::combat::annihilator_picks`).
//! - **"Put into a graveyard from anywhere"** is `zones::gy_arrival`, called where a card reaches a graveyard (a permanent
//!   that dies, a milled, discarded, surveilled or countered card, a token copy that dies) and before a commander goes on to
//!   the command zone (CR 903.9a: it is put into the graveyard and the owner may then move it). It queues
//!   `TrigAct::GyShuffle`, which resolves in `gy_shuffle`: the owner's graveyard goes into their library and the library is
//!   shuffled (`tutors::shuffle_only`: a shuffle is not a search). It resolves whether or not the card is still in the
//!   graveyard (the ability exists apart from it, CR 113.7a), and a commander it finds in the graveyard goes to the command
//!   zone instead (CR 903.9b).
//! - **Cast triggers** (`self_cast`, not queued hooks) choose their target as they go on the stack
//!   (`stack::target_window_card`, CR 601.2c, 603.3d, 608.2b) and resolve before their spell is put on the stack (named
//!   limit ELD-CAST, proposed: the engine's `on_cast` runs `self_cast` first for every card).
//! - **Darksteel Colossus** shares Blightsteel Colossus's replacement (`karn_cards::shuffles_back`): the card never reaches
//!   a graveyard, so a Colossus that is sacrificed or destroyed by -X/-X does not die (no dies trigger), it beats Rest in
//!   Peace, and it is really shuffled into the library (`zones::die`, `zones::to_zone_card`, `zones::put_in_gy`).
//!
//! **The AI (PROVISIONAL, untuned by any sim; every constant below is a named constant a later PR can tune)**: the
//! defender gives up what it values least on one scale (tokens, then spare lands, nonland permanents by `sac_worth`, its
//! commander last); Ulamog's destroy goes to the best opposing nonland permanent it can afford to hit, else a nonbasic
//! land, else its own least loss; Artisan always returns the best creature card; an annihilator creature that survives any
//! one block attacks even when the AI's plan held it back; Ulamog's Crusher attacks each combat (it may drop out at a
//! tax step, which is legal).

use crate::cards::CardDb;
use crate::engine::choice::{Slot, Spec, Tgt, TrigChoice, card_legal, perm_legal, perms_where};
use crate::engine::stack::{self, target_window_card, trigger_window, trigger_window_card};
use crate::engine::values::{epow, etgh, hand_count, hand_proper, indestructible, pval};
use crate::engine::ward::{self, Fodder};
use crate::engine::zones::{Enter, draw, enter, max_by, sac_worth};
use crate::flow::Res;
use crate::hooks::{Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Game, StackItem, StackKind};
use crate::tag::Tag;

pub const ULAMOG_GYRE: &str = "Ulamog, the Infinite Gyre";
pub const KOZILEK_BOT: &str = "Kozilek, Butcher of Truth";
pub const CRUSHER: &str = "Ulamog's Crusher";
pub const ARTISAN: &str = "Artisan of Kozilek";
pub const DARKSTEEL: &str = "Darksteel Colossus";

/// the cards that "attack each combat if able"
const MUST_ATTACK: [&str; 1] = [CRUSHER];

// ------------------------------------------------------------------ PROVISIONAL AI constants
/// the annihilator trigger's importance (what an opponent's ability answer weighs it at)
const ANNI_IMP: f64 = 6.0;
/// the cast triggers' item importance (Kozilek's is the engine's default for a card trigger, 3)
const ULAMOG_IMP: f64 = 7.0;
const ARTISAN_IMP: f64 = 5.0;
/// what the defending AI counts as lost with a land while it keeps more than `ANNI_KEEP_LANDS`, and with one that would
/// leave it that few or fewer
const ANNI_LAND_WORTH: f64 = 2.0;
const ANNI_KEEP_LANDS: usize = 5;
const ANNI_LAND_SHORT: f64 = 8.0;
/// added to its commander's worth, so it goes only when nothing else is left
const ANNI_CMD_COST: f64 = 1000.0;
/// an annihilator creature that survives any one block attacks even when the AI's plan held it back
const ANNI_PRESS: bool = true;
/// Ulamog's destroy: an opposing commander is worth this much more; below the floor an opposing nonbasic land is the target
const ULAMOG_CMD_BONUS: f64 = 3.0;
const ULAMOG_FLOOR: f64 = 1.0;

// ------------------------------------------------------------------ the cards' facts
/// the cards with "when this is put into a graveyard from anywhere, its owner shuffles their graveyard into their
/// library" (Emrakul, the Aeons Torn joins later)
pub fn shuffles_gy(g: &Game, c: CardId) -> bool {
    matches!(&*g.db.get(c).name, ULAMOG_GYRE | KOZILEK_BOT)
}

/// does an opponent of `owner` control a Dauthi Voidwalker that exiles the card instead of letting it reach `owner`'s
/// graveyard? (A replacement in the rules; the engine's Dauthi is a sweep after the fact.)
pub fn dauthi_exiles(g: &Game, owner: PlayerId) -> bool {
    g.opps(owner).any(|q| {
        g.player(q).perms.iter().any(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && !x.neutered && x.name == "Dauthi Voidwalker"
        })
    })
}

/// N of m's annihilator, read from its card as last known (it works after m left): `x` is its +1/+1 counters, any other
/// value the number. None for a card without the ability.
pub fn annihilator_n(g: &Game, m: PermId) -> Option<i32> {
    let cd = g.perm(m).cd?;
    let v = g.db.get(cd).tags.str(Tag::Annihilator)?;
    if v == "x" { Some(g.perm(m).plus.max(0)) } else { v.parse().ok() }
}

/// does the card of permanent m "attack each combat if able"?
pub fn must_attack(g: &Game, m: PermId) -> bool {
    crate::engine::chars::abilities_on(g, m) && g.perm(m).cd.is_some_and(|c| MUST_ATTACK.contains(&&*g.db.get(c).name))
}

// ------------------------------------------------------------------ annihilator
/// "Whenever this creature attacks, defending player sacrifices N permanents of their choice." The hook of every card with
/// the tag `annihilator=N`, queued with the attack batch. Pure up to its window; N and the defender's board are read as it
/// resolves.
fn annihilator_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], d: PlayerId) -> Res<Vec<PermId>> {
    // `atk` holds only the attacking player's creatures, fixed at the event
    if !atk.contains(&src) {
        return Ok(vec![]);
    }
    // the player this creature attacks (a planeswalker's controller): a split attack sends each attacker its own way
    let q = g.atk_targets.iter().find(|x| x.0 == src).map_or(d, |x| x.1);
    let label = format!("annihilator: {} sacrifices permanents", g.player(q).name);
    if !trigger_window(g, p, Some(src), &label, Some(ANNI_IMP))? {
        return Ok(vec![]);
    }
    let Some(n) = annihilator_n(g, src) else { return Ok(vec![]) };
    if g.over || !g.player(q).alive || n <= 0 {
        return Ok(vec![]);
    }
    let name = g.perm(src).cd.map_or_else(|| g.perm(src).name.to_string(), |c| g.db.get(c).name.to_string());
    annihilate(g, q, n as usize, &name)?;
    Ok(vec![])
}

/// `q` sacrifices `n` permanents of their choice (all of them when they have `n` or fewer), as one event
pub fn annihilate(g: &mut Game, q: PlayerId, n: usize, src_name: &str) -> Res {
    let fod = ward::sac_fodder(g, q);
    let k = n.min(fod.len());
    if k == 0 {
        crate::glog!(g, "    {} has nothing to sacrifice to {src_name}'s annihilator", g.player(q).name);
        return Ok(());
    }
    let picks = if k == fod.len() {
        fod // nothing to choose
    } else if crate::human::is_human(g, q) {
        crate::human::combat::annihilator_picks(g, q, &fod, k, src_name)?
    } else {
        ai_anni_picks(g, q, fod, k)
    };
    ward::sacrifice_all(g, q, picks, "to annihilator")
}

/// the k things the AI defender gives up: the k lowest costs on one scale, the land count updated as lands are taken
/// (PROVISIONAL). A token costs `ward::token_worth`; a nonland permanent its `sac_worth` plus what an opposing Tergrid
/// would take with it; a land `ANNI_LAND_WORTH` while q keeps more than `ANNI_KEEP_LANDS` lands, else `ANNI_LAND_SHORT`;
/// q's commander `ANNI_CMD_COST` more.
fn ai_anni_picks(g: &Game, q: PlayerId, fod: Vec<Fodder>, k: usize) -> Vec<Fodder> {
    crate::ai::values::read_as(g, q, || {
        let mut left = fod;
        let mut lands_left = g.player(q).lands.len();
        let is_land = |f: Fodder| matches!(f, Fodder::Perm(m) if g.player(q).lands.contains(&m));
        let mut out = vec![];
        for _ in 0..k {
            let cost = |f: Fodder, lands_left: usize| -> f64 {
                match f {
                    Fodder::Token(kind) => ward::token_worth(kind),
                    Fodder::Perm(m) if is_land(f) => {
                        let base = if lands_left > ANNI_KEEP_LANDS { ANNI_LAND_WORTH } else { ANNI_LAND_SHORT };
                        base + if g.perm(m).is_cmd { ANNI_CMD_COST } else { 0.0 }
                    }
                    Fodder::Perm(m) => {
                        sac_worth(g, m)
                            + crate::ai::table_fixes::steal_cost(g, q, m)
                            + if g.perm(m).is_cmd { ANNI_CMD_COST } else { 0.0 }
                    }
                }
            };
            let Some(i) =
                (0..left.len()).min_by(|&a, &b| cost(left[a], lands_left).total_cmp(&cost(left[b], lands_left)))
            else {
                break;
            };
            let f = left.remove(i);
            if is_land(f) {
                lands_left = lands_left.saturating_sub(1);
            }
            out.push(f);
        }
        out
    })
}

// ------------------------------------------------------------------ the AI's attack rules
/// Whether m survives any single block by d's untapped creatures: indestructible, or more toughness than the greatest
/// power among them and none of them has deathtouch.
fn survives_any_block(g: &Game, m: PermId, d: PlayerId) -> bool {
    if indestructible(g, m) {
        return true;
    }
    let blockers: Vec<PermId> = g
        .player(d)
        .perms
        .iter()
        .copied()
        .filter(|&b| g.is_creature(b) && !g.perm(b).tapped && !g.perm(b).phased)
        .collect();
    let top = blockers.iter().map(|&b| epow(g, b)).max().unwrap_or(0);
    etgh(g, m) > top && !blockers.iter().any(|&b| g.perm(b).dt || crate::engine::combat::kw(g, b, "deathtouch"))
}

/// The AI's declaration, after its groups are final (`combat::combat`): every creature that must attack and is in no group
/// joins `d`'s (the tax step that follows may drop it again, which is legal), and an annihilator creature the plan held back
/// joins `d`'s when it survives any single block (`ANNI_PRESS`: the trigger happens on the attack whatever the block).
/// `pool` is every creature that could attack. A group is made for `d` when there is none.
pub fn force_attackers(
    g: &Game,
    d: PlayerId,
    groups: &mut Vec<(PlayerId, Vec<PermId>)>,
    must: &[PermId],
    pool: &[PermId],
) {
    let add = |m: PermId, groups: &mut Vec<(PlayerId, Vec<PermId>)>| match groups.iter_mut().find(|x| x.0 == d) {
        Some(gr) => gr.1.push(m),
        None => groups.push((d, vec![m])),
    };
    for &m in must {
        if !groups.iter().any(|x| x.1.contains(&m)) {
            add(m, groups);
        }
    }
    if ANNI_PRESS {
        for &m in pool {
            if !groups.iter().any(|x| x.1.contains(&m))
                && annihilator_n(g, m).is_some_and(|n| n >= 1)
                && survives_any_block(g, m, d)
            {
                add(m, groups);
            }
        }
    }
}

// ------------------------------------------------------------------ cast triggers
/// whether permanent `t` is a land (the engine keeps lands in their own list)
fn is_land_perm(g: &Game, t: PermId) -> bool {
    g.player(g.perm(t).owner).lands.contains(&t)
}

const BASIC_LAND_NAMES: [&str; 6] = ["Plains", "Island", "Swamp", "Mountain", "Forest", "Wastes"];

/// the AI's pick for "destroy target permanent" (PROVISIONAL). The opponents' legal nonland permanents that can be
/// destroyed, best by `pval` (an opposing commander `ULAMOG_CMD_BONUS` more), skipping those whose ward it will not pay
/// (it falls back to the whole list rather than to its own permanents); below `ULAMOG_FLOOR` an opposing nonbasic land,
/// else its own least loss: an indestructible permanent (nothing lost), then its cheapest token, then a tapped basic.
fn ulamog_pick(g: &Game, p: PlayerId, legal: &dyn Fn(&Game, PermId) -> bool) -> Option<TrigChoice> {
    let all: Vec<PermId> = perms_where(g, p, None, &|_, _| true)
        .into_iter()
        .filter_map(|t| if let Tgt::Perm(m) = t { Some(m) } else { None })
        .filter(|&m| legal(g, m))
        .collect();
    let opp = |m: &PermId| g.perm(*m).owner != p;
    let nonland_opp: Vec<PermId> =
        all.iter().copied().filter(|m| opp(m) && !is_land_perm(g, *m) && !indestructible(g, *m)).collect();
    let affordable: Vec<PermId> =
        nonland_opp.iter().copied().filter(|&m| ward::ward_affordable(g, p, m, 0, "")).collect();
    let list = if affordable.is_empty() { &nonland_opp } else { &affordable };
    let score = |m: PermId| pval(g, m) + if g.perm(m).is_cmd { ULAMOG_CMD_BONUS } else { 0.0 };
    if let Some(best) = max_by(list, score)
        && score(best) >= ULAMOG_FLOOR
    {
        return Some(TrigChoice::of_perm(best));
    }
    let lands: Vec<PermId> = all
        .iter()
        .copied()
        .filter(|m| {
            opp(m)
                && is_land_perm(g, *m)
                && !indestructible(g, *m)
                && g.perm(*m).cd.is_some_and(|c| !BASIC_LAND_NAMES.contains(&&*g.db.get(c).name))
        })
        .collect();
    if let Some(l) = max_by(&lands, |m| pval(g, m)) {
        return Some(TrigChoice::of_perm(l));
    }
    if let Some(best) = max_by(list, score) {
        return Some(TrigChoice::of_perm(best)); // nothing better: a small opposing permanent is still better than our own
    }
    let mine: Vec<PermId> = all.iter().copied().filter(|m| !opp(m)).collect();
    let pick = mine
        .iter()
        .copied()
        .find(|&m| indestructible(g, m))
        .or_else(|| min_pval(g, &mine.iter().copied().filter(|&m| g.perm(m).token).collect::<Vec<_>>()))
        .or_else(|| {
            let tapped_basics: Vec<PermId> = mine
                .iter()
                .copied()
                .filter(|&m| {
                    is_land_perm(g, m)
                        && g.perm(m).tapped
                        && g.perm(m).cd.is_some_and(|c| BASIC_LAND_NAMES.contains(&&*g.db.get(c).name))
                })
                .collect();
            tapped_basics.first().copied()
        })
        .or_else(|| min_pval(g, &mine));
    pick.map(TrigChoice::of_perm)
}

fn min_pval(g: &Game, xs: &[PermId]) -> Option<PermId> {
    max_by(xs, |m| -pval(g, m))
}

/// "When you cast this spell, destroy target permanent." The target is chosen as the trigger goes on the stack (a person
/// may pick any permanent they may target, their own included, with no way to decline) and the destroy is Reaper King's
/// three ways: a land (`fixes::destroy_land`, ward paid first), an opposing nonland permanent (`removal::apply_removal`,
/// ward paid where it lands), one of the caster's own (a Phantasmal Image is sacrificed, indestructible does nothing).
fn ulamog_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let filter = |_: &Game, _: PermId| true;
    let cands = |g: &Game| perms_where(g, p, None, &filter);
    let legal = |g: &Game, t: Tgt| matches!(t, Tgt::Perm(m) if perm_legal(g, p, None, m, &filter));
    let slot = Slot::one("Ulamog, the Infinite Gyre: destroy which permanent?", &cands, &legal);
    let ai = |g: &Game| -> Option<TrigChoice> { ulamog_pick(g, p, &|g, m| perm_legal(g, p, None, m, &filter)) };
    let Some(ch) =
        target_window_card(g, p, c, "destroy target permanent", Some(ULAMOG_IMP), &Spec::single(&slot), &ai, false)?
    else {
        return Ok(()); // no legal target, countered, or its target is gone
    };
    let Some(t) = ch.perm(0) else { return Ok(()) };
    let q = g.perm(t).owner;
    crate::glog!(g, "    {}: destroy {} ({})", ULAMOG_GYRE, g.perm(t).name, g.player(q).name);
    if is_land_perm(g, t) {
        if q != p && !ward::pay_ward(g, p, t)? {
            return Ok(());
        }
        crate::impls::fixes::destroy_land(g, q, t)?;
    } else if q != p {
        crate::engine::removal::apply_removal(g, Some(p), t, "destroy", Some(c))?;
    } else {
        // the caster's own permanent: a Phantasmal Image is sacrificed whoever targets it; indestructible does nothing
        crate::impls::t6_copies::image_targeted(g, t)?;
        if g.perm(t).on_bf && !indestructible(g, t) {
            crate::engine::removal::apply_removal_rest(g, Some(p), t, crate::sym::intern("destroy"), Some(c))?;
        }
    }
    g.bf_ver += 1;
    crate::engine::life::check_state(g)
}

/// "When you cast this spell, draw four cards."
fn kozilek_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    if trigger_window_card(g, p, c, "draw four cards")? {
        draw(g, p, 4, false)?;
    }
    Ok(())
}

// ================================================================== Kozilek, the Great Distortion
pub const DISTORTION: &str = "Kozilek, the Great Distortion";

/// "When you cast this spell, if you have fewer than seven cards in hand, draw cards equal to the difference." The "if"
/// is checked as it would trigger and again as it resolves (CR 603.4)
fn distortion_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    if hand_count(g, p) < 7 && trigger_window_card(g, p, c, "draw up to seven cards")? {
        let n = 7usize.saturating_sub(hand_count(g, p));
        draw(g, p, n as u32, false)?;
    }
    Ok(())
}

/// p's Kozilek, the Great Distortion on the battlefield, with its abilities
pub fn distortion_of(g: &Game, p: PlayerId) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        !x.phased && !x.neutered && x.cd.is_some_and(|c| &*g.db.get(c).name == DISTORTION)
    })
}

/// the cards p could discard at the stack item `it`: it is a spell, and their mana value is the spell's (X counted)
pub fn distortion_fodder(g: &Game, p: PlayerId, it: &StackItem) -> Vec<CardId> {
    let Some(c) = it.card.filter(|_| it.kind == StackKind::Spell && !it.countered) else { return vec![] };
    let mv = stack::spell_mv(g, c, it.ctx.x);
    hand_proper(g, p).into_iter().filter(|&x| g.db.get(x).cmc == mv).collect()
}

/// the spells on the stack p's Kozilek could target now, newest first (their item ids)
pub fn distortion_targets(g: &Game, p: PlayerId) -> Vec<u32> {
    if distortion_of(g, p).is_none() {
        return vec![];
    }
    g.stack.iter().rev().filter(|it| !distortion_fodder(g, p, it).is_empty()).map(|it| it.id).collect()
}

/// "Discard a card with mana value X: Counter target spell with mana value X." p discards `fodder` as the cost and the
/// ability of `src` goes on the stack aimed at item `id`. True if the ability resolved.
pub fn distort(g: &mut Game, p: PlayerId, src: PermId, id: u32, fodder: CardId) -> Res<bool> {
    let Some((card, imp)) = g.stack.iter().find(|x| x.id == id).and_then(|x| x.card.map(|c| (c, x.imp))) else {
        return Ok(false);
    };
    let Some(kozilek) = g.perm(src).cd else { return Ok(false) };
    let mv = g.db.get(fodder).cmc;
    let what = g.db.get(card).name.to_string();
    crate::glog!(g, "  {} discards {}: {DISTORTION} targets {what}", g.player(p).name, g.db.get(fodder).name);
    crate::engine::zones::discard_cards(g, p, &[fodder])?;
    stack::ability_run(g, p, Some(src), None, &format!("counter {what}"), Some(imp), None, |g| {
        let Some(it) = g.stack.iter().find(|x| x.id == id && !x.countered) else { return Ok(()) };
        // the target's mana value is checked again as the ability resolves (CR 608.2b)
        if it.card != Some(card) || stack::spell_mv(g, card, it.ctx.x) != mv || !stack::counterable(g, it) {
            crate::glog!(g, "    {what} isn't countered");
            return Ok(());
        }
        let owner = it.controller;
        crate::t6stats::counter_hit(g, p, kozilek, owner);
        if let Some(x) = g.stack.iter_mut().find(|x| x.id == id) {
            x.countered = true;
            x.countered_by = Some(kozilek);
        }
        g.last_counter = Some(kozilek);
        crate::glog!(g, "    {what} is countered ({DISTORTION})");
        Ok(())
    })
}

/// The AI q with Kozilek answers the opponent's spell `id` when it is worth countering (or counters q's important spell):
/// it discards the card it values least among those with the spell's mana value. True if it activated.
pub fn distortion_respond(g: &mut Game, q: PlayerId, id: u32) -> Res<bool> {
    let Some(src) = distortion_of(g, q) else { return Ok(false) };
    let Some(it) = g.stack.iter().find(|x| x.id == id).cloned() else { return Ok(false) };
    if it.controller == q || !stack::counterable(g, &it) {
        return Ok(false);
    }
    let worth = match it.ctx.counter.or(it.ctx.aim) {
        // a counterspell: answer it only to save q's own important spell
        Some(t) => g.stack.iter().any(|x| x.id == t && x.controller == q && x.imp >= 6.0),
        None => {
            let val = stack::value_seen_by(g, q, &it);
            val > 0.0 && val >= stack::ai_counter_threshold(g, q)
        }
    };
    let fodder = distortion_fodder(g, q, &it);
    let cost = |x: CardId| crate::engine::tutors::card_worth(g, q, x, true);
    let Some(card) = fodder.into_iter().min_by(|&a, &b| cost(a).total_cmp(&cost(b))).filter(|_| worth) else {
        return Ok(false);
    };
    distort(g, q, src, id, card)?;
    Ok(true)
}

/// the creature cards in p's graveyard (one entry per card)
fn gy_creatures(g: &Game, p: PlayerId) -> Vec<CardId> {
    g.player(p).gy.iter().copied().filter(|&x| g.db.get(x).creature).collect()
}

/// "When you cast this spell, you may return target creature card from your graveyard to the battlefield." The target is
/// chosen as the trigger goes on the stack (required when any creature card is there; none: no trigger); the person is
/// asked yes or no as it resolves, after the target is checked again (CR 608.2d); the AI always returns the card (PROVISIONAL).
/// The returned card is not cast.
fn artisan_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let cands = |g: &Game| gy_creatures(g, p).into_iter().map(|x| Tgt::Card(x, p)).collect::<Vec<_>>();
    let legal =
        |g: &Game, t: Tgt| matches!(t, Tgt::Card(x, q) if q == p && card_legal(g, p, x) && g.db.get(x).creature);
    let slot = Slot::one("Artisan of Kozilek: return which creature card from your graveyard?", &cands, &legal);
    let ai = |g: &Game| -> Option<TrigChoice> {
        let best = max_by(&gy_creatures(g, p), |x| {
            crate::engine::tutors::card_worth(g, p, x, true) + 0.1 * g.db.get(x).cmc as f64
        })?;
        Some(TrigChoice::of(Tgt::Card(best, p)))
    };
    let Some(ch) = target_window_card(
        g,
        p,
        c,
        "return target creature card from your graveyard to the battlefield",
        Some(ARTISAN_IMP),
        &Spec::single(&slot),
        &ai,
        true,
    )?
    else {
        return Ok(());
    };
    let Some(x) = ch.card(0) else { return Ok(()) };
    let pl = g.player_mut(p);
    let Some(i) = pl.gy.iter().position(|&y| y == x) else { return Ok(()) };
    pl.gy.remove(i);
    crate::glog!(g, "    {} returns {} to the battlefield ({})", g.player(p).name, g.db.get(x).name, ARTISAN);
    enter(g, p, x, Enter::default())?;
    Ok(())
}

// ------------------------------------------------------------------ the graveyard shuffle
/// `TrigAct::GyShuffle`: card `c` was put into `owner`'s graveyard, and `owner` controls it: "its owner shuffles their
/// graveyard into their library". The window comes first and nothing is read before it: the trigger resolves whether or
/// not the card is still in the graveyard. A commander found in the graveyard goes to the command zone instead of the
/// library (CR 903.9b). It is a shuffle, not a search (no Archivist of Oghma, no Wan Shi Tong).
pub fn gy_shuffle(g: &mut Game, owner: PlayerId, c: CardId) -> Res {
    if !trigger_window_card(g, owner, c, "its owner shuffles their graveyard into their library")? {
        return Ok(());
    }
    if g.over || !g.player(owner).alive {
        return Ok(());
    }
    let gy = std::mem::take(&mut g.player_mut(owner).gy);
    let n = gy.len();
    for x in gy {
        crate::impls::snapcaster::forget(g, owner, x);
        if g.player(owner).is_commander(x) {
            g.player_mut(owner).set_cmd_zone(x, true);
        } else {
            g.player_mut(owner).library.push(x);
        }
    }
    // its entries name graveyard cards: a later "that card" trigger of the discard finds nothing
    g.player_mut(owner).discard_pending.clear();
    crate::engine::tutors::shuffle_only(g, owner);
    crate::glog!(
        g,
        "    {} shuffles their graveyard ({n} cards) into their library ({})",
        g.player(owner).name,
        g.db.get(c).name
    );
    Ok(())
}

// ------------------------------------------------------------------ registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, ULAMOG_GYRE)?.self_cast = Some(ulamog_cast);
    r.card(db, KOZILEK_BOT)?.self_cast = Some(kozilek_cast);
    r.card(db, DISTORTION)?.self_cast = Some(distortion_cast);
    r.card(db, ARTISAN)?.self_cast = Some(artisan_cast);
    // the generic base: every card that has the tag annihilator=N
    for def in db.iter().filter(|d| d.tags.str(Tag::Annihilator).is_some()) {
        let name = def.name.to_string();
        let c = r.card(db, &name)?;
        if c.attack.is_some() {
            return Err(format!("{name}: has its own attack hook; call eldrazi_core::annihilator_attack from it"));
        }
        c.attack = Some(annihilator_attack); // queued, never `at_once`: it goes with the attack batch
    }
    Ok(())
}
