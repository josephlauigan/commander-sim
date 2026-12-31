//! The Eldrazi cast and enters creatures of the molecule_man deck (E2a). Oracle text (data/scryfall_cache.json):
//!
//! - **Thought-Knot Seer** ({3}{C}, 4/4): "When this creature enters, target opponent reveals their hand. You choose a
//!   nonland card from it and exile that card. When this creature leaves the battlefield, target opponent draws a card."
//! - **Oblivion Sower** ({6}, 5/8): "When you cast this spell, target opponent exiles the top four cards of their library,
//!   then you may put any number of land cards that player owns from exile onto the battlefield under your control."
//! - **Desolation Twin** ({10}, 10/10): "When you cast this spell, create a 10/10 colorless Eldrazi creature token."
//! - **Matter Reshaper** ({2}{C}, 3/2): "When this creature dies, reveal the top card of your library. You may put that card
//!   onto the battlefield if it's a permanent card with mana value 3 or less. Otherwise, put that card into your hand."
//! - **Ulamog, the Ceaseless Hunger** ({10}, 10/10, legendary): "When you cast this spell, exile two target permanents.
//!   Indestructible. Whenever Ulamog attacks, defending player exiles the top twenty cards of their library."
//!
//! How each is built:
//!
//! - **Thought-Knot Seer** has two queued hooks, each marked in `push_choice::PUSH_CHOICE`: the target opponent is chosen as
//!   the trigger goes on the stack. As the enters trigger resolves the hand is revealed (every card is logged) and its
//!   controller chooses a nonland card, which goes to the opponent's exile for good (the leaves trigger does not return
//!   it); a commander card goes to the command zone instead (its owner, if a person, is asked). The leaves trigger is the card's own ability, so it fires for
//!   a bounced, exiled or dead Seer, once more for each Teysa, and not for a Seer that Hushbringer hushes.
//! - **Oblivion Sower, Desolation Twin and Ulamog** are `self_cast`: not queued hooks, so they choose their targets as they
//!   go on the stack (`stack::target_window_card`) and resolve before their spell is put on the stack (named limit
//!   ELD-CAST, proposed: the engine's `on_cast` runs `self_cast` first for every card). Their results match the rules: the
//!   token, the lands and the exile happen whether or not the spell is countered.
//! - **Matter Reshaper** is a queued `self_dies` hook; the top card of the trigger controller's library is read only
//!   after the window, and it leaves the library only after a person has answered.
//! - **Ulamog's attack trigger** is a queued `attack` hook, queued with the attack batch like annihilator.
//!
//! **The AI (PROVISIONAL, untuned by any sim; every number below is a named constant a later PR can tune)**: see
//! `tks_reveal_pick`, `tks_card_pick`, `tks_draw_pick`, `sower_pick`, `hunger_pick` and `reshaper_wants`.

use crate::cards::{CardDb, Colors};
use crate::engine::choice::{self, Slot, Spec, Tgt, TrigChoice, perm_legal, perms_where};
use crate::engine::hooks::trigger_controller;
use crate::engine::stack::{target_window, target_window_card, trigger_window, trigger_window_card};
use crate::engine::values::{card_name, hand_count, hand_proper, pval, threat};
use crate::engine::zones::{Enter, Tokens, draw, enter, make_tokens};
use crate::engine::{turn, tutors, ward};
use crate::flow::Res;
use crate::hooks::{Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;

pub const TKS: &str = "Thought-Knot Seer";
pub const SOWER: &str = "Oblivion Sower";
pub const TWIN: &str = "Desolation Twin";
pub const RESHAPER: &str = "Matter Reshaper";
pub const HUNGER: &str = "Ulamog, the Ceaseless Hunger";
pub const DEFILER: &str = "Ulamog, the Defiler";

// ------------------------------------------------------------------ PROVISIONAL AI constants
/// the enters trigger's item importance (what an opponent's ability answer weighs it at)
const TKS_IMP: f64 = 5.0;
/// the leaves trigger's
const TKS_LTB_IMP: f64 = 2.0;
const SOWER_IMP: f64 = 5.0;
/// the AI puts every land card it may onto the battlefield
const SOWER_TAKE_ALL: bool = true;
const RESHAPER_IMP: f64 = 4.0;
const HUNGER_IMP: f64 = 7.0;
const HUNGER_ATK_IMP: f64 = 5.0;
/// Ulamog's exile: an opposing commander is worth this much more; below the floor a nonbasic land comes first
const HUNGER_CMD_BONUS: f64 = 3.0;
const HUNGER_FLOOR: f64 = 1.0;
/// how many cards Sower and Ulamog's attack exile from the top of a library
const SOWER_EXILE: usize = 4;
const HUNGER_ATK_EXILE: usize = 20;

// ------------------------------------------------------------------ helpers
/// the opponents `p`'s ability may target, as players
fn opp_players(g: &Game, p: PlayerId) -> Vec<PlayerId> {
    choice::players_where(g, p, &|_, q| q != p)
        .into_iter()
        .filter_map(|t| if let Tgt::Player(q) = t { Some(q) } else { None })
        .collect()
}

/// the opponent slot of every card here: one target opponent
fn is_opp_target(g: &Game, p: PlayerId, t: Tgt) -> bool {
    matches!(t, Tgt::Player(q) if q != p && choice::player_legal(g, p, q, &|_, _| true))
}

/// the player in `xs` with the greatest key, ties broken by the greater second key (the first such player)
fn best_player(xs: &[PlayerId], key: impl Fn(PlayerId) -> (f64, f64)) -> Option<PlayerId> {
    let mut best: Option<(PlayerId, (f64, f64))> = None;
    for &x in xs {
        let k = key(x);
        if best.is_none_or(|b| k.0 > b.1.0 || (k.0 == b.1.0 && k.1 > b.1.1)) {
            best = Some((x, k));
        }
    }
    best.map(|b| b.0)
}

/// card `c` goes to q's exile, or, if it is q's commander, to the command zone instead (CR 903.9a): a person who owns it is
/// asked, an AI seat always takes the command zone. The caller has already taken it out of the zone it came from.
fn exile_or_command_zone(g: &mut Game, q: PlayerId, c: CardId) -> Res {
    if g.player(q).is_commander(c) {
        let to_zone = if crate::human::is_human(g, q) {
            let prompt = format!("{}: put it into the command zone instead of exile?", g.db.get(c).name);
            crate::human::choices::yes_no(g, q, &prompt)?
        } else {
            true
        };
        if to_zone {
            g.player_mut(q).set_cmd_zone(c, true);
            return Ok(());
        }
    }
    g.player_mut(q).exile.push(c);
    Ok(())
}

/// take the top `n` cards of q's library (fewer when it has fewer) as one batch, top card first, and put each into q's
/// exile, face up (the top of a library is the end of the `Vec`); a commander card goes to the command zone as it is
/// exiled (`exile_or_command_zone`). Not a mill: nothing reaches a graveyard.
fn exile_top(g: &mut Game, q: PlayerId, n: usize) -> Res<Vec<CardId>> {
    let lib = &mut g.player_mut(q).library;
    let at = lib.len().saturating_sub(n);
    let batch: Vec<CardId> = lib[at..].iter().rev().copied().collect();
    lib.truncate(at);
    for &c in &batch {
        exile_or_command_zone(g, q, c)?;
    }
    if !batch.is_empty() {
        crate::impls::bulk_white::note_card_exiled(g, q);
    }
    Ok(batch)
}

fn names_of(g: &Game, cs: &[CardId]) -> String {
    cs.iter().map(|&c| g.db.get(c).name.to_string()).collect::<Vec<_>>().join(", ")
}

/// a land card enters the battlefield under p's control without being played, as `yoshimaru_p7::land_enters` does it (no
/// land drop; a shock land asks a person about the life; its enters ability and landfall), but its owner is `owner` from the
/// moment it exists, so an effect that destroys it as it enters puts the card where it belongs
fn land_enters_owned(g: &mut Game, p: PlayerId, owner: PlayerId, cd: CardId) -> Res<PermId> {
    let tapped = crate::engine::turn::entering_tapped(g, p, cd)?;
    let l = g.add_land(p, cd, tapped);
    g.owners_exile(l, p, owner);
    g.perm_mut(l).orig = owner;
    crate::cardcode::land_etb(g, p, l)?;
    turn::land_arrives(g, p, l, cd)?;
    Ok(l)
}

// ------------------------------------------------------------------ Thought-Knot Seer
/// The AI's target opponent for the reveal: among those it may target, the ones with cards in hand first; then the most
/// threatening board, ties to the larger hand. Reads only public information. Pure.
pub fn tks_reveal_pick(g: &Game, o: PlayerId) -> Option<PlayerId> {
    let os = opp_players(g, o);
    let with: Vec<PlayerId> = os.iter().copied().filter(|&q| hand_count(g, q) > 0).collect();
    let pool = if with.is_empty() { &os } else { &with };
    best_player(pool, |q| (threat(g, o, q), hand_count(g, q) as f64))
}

/// The AI's target opponent for the draw: the least threatening, ties to the fewer cards in hand. Pure.
pub fn tks_draw_pick(g: &Game, o: PlayerId) -> Option<PlayerId> {
    best_player(&opp_players(g, o), |q| (-threat(g, o, q), -(hand_count(g, q) as f64)))
}

/// The AI's nonland card to exile: the one worth most to its holder, ties to the higher mana value. Pure.
pub fn tks_card_pick(g: &Game, q: PlayerId, cands: &[CardId]) -> Option<CardId> {
    let mut best: Option<(CardId, (f64, u32))> = None;
    for &c in cands {
        let k = (tutors::card_worth(g, q, c, false), g.db.get(c).cmc);
        if best.is_none_or(|b| k.0 > b.1.0 || (k.0 == b.1.0 && k.1 > b.1.1)) {
            best = Some((c, k));
        }
    }
    best.map(|b| b.0)
}

/// "When this creature enters, target opponent reveals their hand. You choose a nonland card from it and exile that card."
/// The opponent is chosen as the trigger goes on the stack; the hand is read only after the window.
fn tks_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = trigger_controller(g, src);
    let cands = |g: &Game| choice::players_where(g, o, &|_, q| q != o);
    let legal = |g: &Game, t: Tgt| is_opp_target(g, o, t);
    let slot = Slot::one("Thought-Knot Seer: which opponent reveals their hand?", &cands, &legal);
    let ai = |g: &Game| tks_reveal_pick(g, o).map(TrigChoice::of_player);
    let Some(ch) = target_window(
        g,
        o,
        Some(src),
        "target opponent reveals their hand; you exile a nonland card from it",
        Some(TKS_IMP),
        &Spec::single(&slot),
        &ai,
    )?
    else {
        return Ok(());
    };
    let Some(q) = ch.player(0) else { return Ok(()) };
    if g.over || !g.player(q).alive {
        return Ok(());
    }
    // the real hand (cards held there as exiled are not in it), shown to the controller and logged
    let hand = hand_proper(g, q);
    crate::glog!(g, "    {} reveals their hand: {}", g.player(q).name, names_of(g, &hand));
    let nonland: Vec<CardId> = hand.iter().copied().filter(|&c| !g.db.get(c).land).collect();
    if nonland.is_empty() {
        crate::glog!(g, "    {} has no nonland card for {TKS} to exile", g.player(q).name);
        return Ok(());
    }
    let pick = if crate::human::is_human(g, o) {
        let labels: Vec<String> = nonland.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
        let prompt = format!(
            "{TKS}: exile which nonland card from {}'s hand? Their whole hand: {}",
            g.player(q).name,
            names_of(g, &hand)
        );
        nonland[crate::human::choices::choose_one(g, o, "card", &prompt, &labels)?]
    } else {
        match tks_card_pick(g, q, &nonland) {
            Some(c) => c,
            None => return Ok(()),
        }
    };
    // the first copy of the id in hand order is a real one: `hand_proper` hides the last copies of an id that is also held
    // exiled
    let pl = g.player_mut(q);
    let Some(i) = pl.hand.iter().position(|&x| x == pick) else { return Ok(()) };
    pl.hand.remove(i);
    exile_or_command_zone(g, q, pick)?; // a commander may go to the command zone instead (CR 903.9a)
    crate::impls::bulk_white::note_card_exiled(g, q);
    crate::glog!(g, "    {TKS} exiles {} from {}'s hand", g.db.get(pick).name, g.player(q).name);
    Ok(())
}

/// "When this creature leaves the battlefield, target opponent draws a card."
fn tks_leaves(g: &mut Game, src: Src, m: PermId) -> Res {
    if m != src || g.perm(src).neutered {
        return Ok(()); // abilities off (Humility, face down): no trigger (the engine's leaves dispatch does not look)
    }
    let o = trigger_controller(g, src);
    let cands = |g: &Game| choice::players_where(g, o, &|_, q| q != o);
    let legal = |g: &Game, t: Tgt| is_opp_target(g, o, t);
    let slot = Slot::one("Thought-Knot Seer: which opponent draws a card?", &cands, &legal);
    let ai = |g: &Game| tks_draw_pick(g, o).map(TrigChoice::of_player);
    let Some(ch) =
        target_window(g, o, Some(src), "target opponent draws a card", Some(TKS_LTB_IMP), &Spec::single(&slot), &ai)?
    else {
        return Ok(());
    };
    let Some(q) = ch.player(0) else { return Ok(()) };
    if g.over || !g.player(q).alive {
        return Ok(());
    }
    draw(g, q, 1, false)
}

// ------------------------------------------------------------------ Oblivion Sower
/// The AI's target opponent: the one with the most land cards they own in exile, ties to the more threatening board. Pure.
pub fn sower_pick(g: &Game, p: PlayerId) -> Option<PlayerId> {
    let lands_in_exile = |q: PlayerId| g.player(q).exile.iter().filter(|&&c| g.db.get(c).land).count() as f64;
    best_player(&opp_players(g, p), |q| (lands_in_exile(q), threat(g, p, q)))
}

/// "When you cast this spell, target opponent exiles the top four cards of their library, then you may put any number of land
/// cards that player owns from exile onto the battlefield under your control." The opponent is chosen as the trigger goes
/// on the stack. Every land card in that opponent's exile may be taken (earlier exiles too; face-down cards are in another
/// store). The lands stay their owner's: they go to that owner's graveyard. A person picks any number; the AI takes all.
fn sower_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let cands = |g: &Game| choice::players_where(g, p, &|_, q| q != p);
    let legal = |g: &Game, t: Tgt| is_opp_target(g, p, t);
    let slot = Slot::one("Oblivion Sower: which opponent exiles the top four cards of their library?", &cands, &legal);
    let ai = |g: &Game| sower_pick(g, p).map(TrigChoice::of_player);
    let Some(ch) = target_window_card(
        g,
        p,
        c,
        "target opponent exiles the top four cards of their library; you may put lands they own from exile onto the battlefield",
        Some(SOWER_IMP),
        &Spec::single(&slot),
        &ai,
        false,
    )?
    else {
        return Ok(());
    };
    let Some(q) = ch.player(0) else { return Ok(()) };
    if g.over || !g.player(q).alive {
        return Ok(());
    }
    let batch = exile_top(g, q, SOWER_EXILE)?;
    crate::glog!(
        g,
        "    {} exiles the top {} cards of their library: {}",
        g.player(q).name,
        batch.len(),
        names_of(g, &batch)
    );
    let lands: Vec<CardId> = g.player(q).exile.iter().copied().filter(|&x| g.db.get(x).land).collect();
    if lands.is_empty() {
        return Ok(());
    }
    let picks = if crate::human::is_human(g, p) {
        crate::human::choices::pick_any(
            g,
            p,
            &lands,
            "Oblivion Sower: put which land cards onto the battlefield under your control?",
            "done",
        )?
    } else if SOWER_TAKE_ALL {
        lands
    } else {
        vec![]
    };
    for cd in picks {
        // the oldest object of that card in the owner's exile; one that is gone meanwhile (a landfall trigger) is skipped
        if !g.player_mut(q).exile.take(cd) {
            continue;
        }
        crate::glog!(
            g,
            "    {} puts {} onto the battlefield ({}'s land)",
            g.player(p).name,
            g.db.get(cd).name,
            g.player(q).name
        );
        land_enters_owned(g, p, q, cd)?;
    }
    g.bf_ver += 1;
    Ok(())
}

// ------------------------------------------------------------------ Desolation Twin
/// "When you cast this spell, create a 10/10 colorless Eldrazi creature token." The token is made as the spell is cast, so
/// it exists even if Twin is countered; the card's own record makes no token as it enters (`pool_remove_tags`).
fn twin_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    if !trigger_window_card(g, p, c, "create a 10/10 colorless Eldrazi creature token")? {
        return Ok(());
    }
    let spec = Tokens { color: Some(Colors::NONE), types: vec!["eldrazi"], ..Tokens::new(1, 10) };
    make_tokens(g, p, spec)?;
    Ok(())
}

// ------------------------------------------------------------------ Matter Reshaper
/// does the AI put card `c` onto the battlefield (it is eligible)? Yes, unless it is legendary and the AI already controls a
/// permanent with that name (PROVISIONAL).
pub fn reshaper_wants(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    if !d.tag(crate::tag::Tag::Leg) {
        return true;
    }
    let pl = g.player(p);
    !pl.perms.iter().chain(pl.lands.iter()).any(|&m| g.perm(m).on_bf && card_name(g, m) == Some(&*d.name))
}

/// "When this creature dies, reveal the top card of your library. You may put that card onto the battlefield if it's a
/// permanent card with mana value 3 or less. Otherwise, put that card into your hand." The library read is the trigger
/// controller's (a stolen Reshaper reveals its controller's), after the window; a card that is not put onto the battlefield
/// goes to the hand.
fn reshaper_dies(g: &mut Game, src: Src, m: PermId, _cause: crate::sym::Sym) -> Res {
    if m != src || g.perm(src).neutered {
        return Ok(()); // abilities off (Humility, face down): no trigger (the engine's dies dispatch does not look)
    }
    let p = trigger_controller(g, src);
    if !trigger_window(
        g,
        p,
        Some(src),
        "reveal the top card of your library: a permanent card of mana value 3 or less onto the battlefield, otherwise into your hand",
        Some(RESHAPER_IMP),
    )? {
        return Ok(());
    }
    if g.over || !g.player(p).alive {
        return Ok(());
    }
    let Some(&top) = g.player(p).library.last() else {
        crate::glog!(g, "    {}'s library is empty: {RESHAPER} reveals nothing", g.player(p).name);
        return Ok(());
    };
    let d = g.db.get(top);
    let eligible = crate::impls::kr_bridge::is_permanent_card(g, top) && d.cmc <= 3;
    crate::glog!(g, "    {RESHAPER} reveals {}", d.name);
    let put = eligible
        && if crate::human::is_human(g, p) {
            crate::human::choices::yes_no(
                g,
                p,
                &format!("{RESHAPER}: put {} onto the battlefield? (no: into your hand)", d.name),
            )?
        } else {
            reshaper_wants(g, p, top)
        };
    // the card leaves the library only now, after the answer
    g.player_mut(p).library.pop();
    if put {
        if g.db.get(top).land {
            crate::impls::yoshimaru_p7::land_enters(g, p, top)?;
        } else {
            enter(g, p, top, Enter::default())?;
        }
    } else {
        g.player_mut(p).hand.push(top);
    }
    g.bf_ver += 1;
    Ok(())
}

// ------------------------------------------------------------------ Ulamog, the Ceaseless Hunger
/// The AI's two permanents to exile (PROVISIONAL), the first two distinct legal ones of these tiers in order: opposing
/// nonland permanents (indestructible ones too) whose ward it can pay, worth at least the floor by `pval` (an opposing
/// commander `HUNGER_CMD_BONUS` more), best first; opposing nonbasic lands, best first; the other opposing nonland
/// permanents, best first; opposing basic lands, untapped first; its own: tokens (the cheapest first), then tapped basic
/// lands, then the rest, least valuable first. Pure.
pub fn hunger_pick(g: &Game, p: PlayerId, legal: &dyn Fn(&Game, PermId) -> bool) -> Option<TrigChoice> {
    let all: Vec<PermId> = perms_where(g, p, None, &|_, _| true)
        .into_iter()
        .filter_map(|t| if let Tgt::Perm(m) = t { Some(m) } else { None })
        .filter(|&m| legal(g, m))
        .collect();
    let is_land = |m: PermId| crate::impls::yoshimaru_p7::in_lands(g, m);
    let basic = |m: PermId| g.perm(m).cd.is_some_and(|c| g.db.get(c).basic);
    let score = |m: PermId| pval(g, m) + if g.perm(m).is_cmd { HUNGER_CMD_BONUS } else { 0.0 };
    let by_best = |xs: &mut Vec<PermId>| xs.sort_by(|&a, &b| score(b).total_cmp(&score(a)));
    let opp = |m: &PermId| g.perm(*m).owner != p;
    let mut nonland: Vec<PermId> = all.iter().copied().filter(|m| opp(m) && !is_land(*m)).collect();
    by_best(&mut nonland);
    let (t1, rest): (Vec<PermId>, Vec<PermId>) =
        nonland.into_iter().partition(|&m| ward::ward_affordable(g, p, m, 0, "") && score(m) >= HUNGER_FLOOR);
    let mut nonbasic: Vec<PermId> = all.iter().copied().filter(|m| opp(m) && is_land(*m) && !basic(*m)).collect();
    by_best(&mut nonbasic);
    let mut basics: Vec<PermId> = all.iter().copied().filter(|m| opp(m) && is_land(*m) && basic(*m)).collect();
    basics.sort_by(|&a, &b| g.perm(a).tapped.cmp(&g.perm(b).tapped).then(score(b).total_cmp(&score(a))));
    let mine: Vec<PermId> = all.iter().copied().filter(|m| !opp(m)).collect();
    let rank = |m: PermId| -> u8 {
        if g.perm(m).token {
            0
        } else if is_land(m) && basic(m) && g.perm(m).tapped {
            1
        } else {
            2
        }
    };
    let mut own = mine;
    own.sort_by(|&a, &b| rank(a).cmp(&rank(b)).then(pval(g, a).total_cmp(&pval(g, b))));
    let mut order: Vec<PermId> = vec![];
    for m in t1.into_iter().chain(nonbasic).chain(rest).chain(basics).chain(own) {
        if !order.contains(&m) {
            order.push(m);
        }
    }
    // one trigger: the two it takes are ones whose wards it pays together (CR 702.21a); both targets are mandatory, so
    // with fewer than two such, the next in order fills the place
    let ranked: Vec<(PermId, usize)> = order.iter().map(|&m| (m, 0)).collect();
    let mut two = ward::ward_picks(g, p, &ranked, &[2]);
    let fill: Vec<PermId> = order.into_iter().filter(|m| !two.contains(m)).take(2 - two.len()).collect();
    two.extend(fill);
    let (a, b) = (*two.first()?, *two.get(1)?);
    Some(TrigChoice::of_perm(a).and(0, Tgt::Perm(b)))
}

/// "When you cast this spell, exile two target permanents." Exactly two distinct targets, chosen as the trigger goes on the
/// stack (with fewer than two legal targets there is no trigger, CR 603.3d); a target that is illegal as it resolves is
/// dropped and the other is still exiled (CR 608.2b), and one made illegal by an earlier target's protection response (a
/// Teferi's Protection phases out the other target too) is dropped the same way. Ward counters the whole trigger (CR
/// 702.21a), so every ward on an opponent's target is paid first, in target order, and the first unpaid one ends it. Then,
/// per target: a land goes through `exile_land`; any other permanent becomes the target (an opponent's), Phantasmal Image
/// is sacrificed, an opponent's owner may protect it (`ai::protect_response`, not the caster's own), and
/// `apply_removal_rest(None, .., None)` exiles it. It is an ability: no spell is passed, so the spell-only taxes (Terror of
/// the Peaks) are not charged, and no actor, since the wards are already paid.
fn hunger_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let filter = |_: &Game, _: PermId| true;
    let cands = |g: &Game| perms_where(g, p, None, &filter);
    let legal = |g: &Game, t: Tgt| matches!(t, Tgt::Perm(m) if perm_legal(g, p, None, m, &filter));
    let slot = Slot {
        label: "Ulamog, the Ceaseless Hunger: exile which two permanents?",
        min: 2,
        max: 2,
        mode: None,
        cands: &cands,
        legal: &legal,
        batched: false,
        asked: false,
    };
    let ai = |g: &Game| hunger_pick(g, p, &|g, m| perm_legal(g, p, None, m, &filter));
    let Some(ch) =
        target_window_card(g, p, c, "exile two target permanents", Some(HUNGER_IMP), &Spec::single(&slot), &ai, false)?
    else {
        return Ok(());
    };
    let targets: Vec<PermId> = ch.perms(0).into_iter().filter(|&t| g.perm(t).on_bf).collect();
    // Ward counters the whole trigger, not one target's part of it (CR 702.21a): every ward on an opponent's target is paid
    // first, in target order, and the first one left unpaid ends the trigger with nothing exiled
    for &t in &targets {
        if g.perm(t).owner != p && !crate::engine::ward::pay_ward(g, p, t)? {
            crate::glog!(g, "    {HUNGER}: the trigger is countered, nothing is exiled");
            g.bf_ver += 1;
            return crate::engine::life::check_state(g);
        }
    }
    for t in targets {
        // an earlier target's protection response can phase this one out or hide it (CR 608.2b)
        if !g.perm(t).on_bf || !perm_legal(g, p, None, t, &filter) {
            continue;
        }
        let q = g.perm(t).owner;
        crate::glog!(g, "    {HUNGER}: exile {} ({})", g.perm(t).name, g.player(q).name);
        if crate::impls::yoshimaru_p7::in_lands(g, t) {
            // a land: its owner has no protection response to it
            crate::impls::yoshimaru_p7::exile_land(g, t)?;
            continue;
        }
        // a permanent: becomes the target of an opponent's ability, may be protected, then exiled. This is an ability, not a
        // spell, so it passes no spell (Terror of the Peaks taxes spells, and `removal_taxes` runs only for one); the wards
        // are already paid, so the removal runs with no actor
        if q != p {
            crate::impls::bites::becomes_target(g, t, p)?;
            crate::impls::green_cards::becomes_target(g, t, p)?;
        }
        if crate::impls::t6_copies::image_targeted(g, t)? && !g.perm(t).on_bf {
            continue;
        }
        let exile = crate::sym::intern("exile");
        if q != p && crate::ai::protect_response(g, q, t, exile, Some(p), Some(c))? {
            crate::glog!(g, "    {} protects {}", g.player(q).name, g.perm(t).name);
            crate::holdstats::protected(g, q, t);
            continue;
        }
        if g.perm(t).on_bf {
            crate::t6stats::removal_hit(g, p, None, q);
            crate::engine::removal::apply_removal_rest(g, None, t, exile, None)?;
        }
    }
    g.bf_ver += 1;
    crate::engine::life::check_state(g)
}

/// "Whenever Ulamog attacks, defending player exiles the top twenty cards of their library." Queued with the attack batch;
/// pure up to its window. The defending player is the one this creature attacks (a planeswalker's controller). The cards
/// are exiled face up and stay their owner's; a library of fewer cards is exiled whole and nobody loses for it.
fn hunger_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], d: PlayerId) -> Res<Vec<PermId>> {
    if !atk.contains(&src) {
        return Ok(vec![]);
    }
    let q = g.atk_targets.iter().find(|x| x.0 == src).map_or(d, |x| x.1);
    if !trigger_window(
        g,
        p,
        Some(src),
        "defending player exiles the top twenty cards of their library",
        Some(HUNGER_ATK_IMP),
    )? {
        return Ok(vec![]);
    }
    if g.over || !g.player(q).alive {
        return Ok(vec![]);
    }
    let batch = exile_top(g, q, HUNGER_ATK_EXILE)?;
    crate::glog!(g, "    {} exiles the top {} cards of their library ({HUNGER})", g.player(q).name, batch.len());
    Ok(vec![])
}

// ------------------------------------------------------------------ Ulamog, the Defiler
/// "When you cast this spell, target opponent exiles the top half of their library, rounded up." The AI aims at the
/// opponent with the most cards left, ties to the more threatening board
fn defiler_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let cands = |g: &Game| choice::players_where(g, p, &|_, q| q != p);
    let legal = |g: &Game, t: Tgt| is_opp_target(g, p, t);
    let slot = Slot::one("Ulamog, the Defiler: which opponent exiles the top half of their library?", &cands, &legal);
    let ai = |g: &Game| {
        best_player(&opp_players(g, p), |q| (g.player(q).library.len() as f64, threat(g, p, q)))
            .map(TrigChoice::of_player)
    };
    let name = "target opponent exiles the top half of their library";
    let Some(ch) = target_window_card(g, p, c, name, Some(HUNGER_IMP), &Spec::single(&slot), &ai, false)? else {
        return Ok(());
    };
    let Some(q) = ch.player(0) else { return Ok(()) };
    if g.over || !g.player(q).alive {
        return Ok(());
    }
    let n = g.player(q).library.len().div_ceil(2);
    let batch = exile_top(g, q, n)?;
    crate::glog!(
        g,
        "    {} exiles the top {} cards of their library (Ulamog, the Defiler)",
        g.player(q).name,
        batch.len()
    );
    Ok(())
}

/// Ulamog's as-enters counter replacement, before enter_counters applies counter replacements (CR 614.12).
pub(crate) fn defiler_counters(g: &Game, c: CardId) -> i32 {
    if &*g.db.get(c).name != DEFILER {
        return 0;
    }
    g.players
        .iter()
        .flat_map(|p| {
            p.exile
                .iter()
                .copied()
                .chain(p.impulse.iter().copied())
                .chain(p.impulse_long.iter().map(|x| x.0))
                .chain(p.agent_ids.iter().copied())
        })
        .map(|c| g.db.get(c).cmc as i32)
        .max()
        .unwrap_or(0)
}

// ------------------------------------------------------------------ registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    {
        let c = r.card(db, TKS)?;
        c.etb = Some(tks_etb); // queued, never `at_once`: both are triggers
        c.leaves = Some(tks_leaves);
    }
    r.card(db, SOWER)?.self_cast = Some(sower_cast);
    r.card(db, DEFILER)?.self_cast = Some(defiler_cast);
    r.card(db, TWIN)?.self_cast = Some(twin_cast);
    r.card(db, RESHAPER)?.self_dies = Some(reshaper_dies);
    let c = r.card(db, HUNGER)?;
    c.self_cast = Some(hunger_cast);
    if c.attack.is_some() {
        return Err(format!("{HUNGER}: has its own attack hook"));
    }
    c.attack = Some(hunger_attack); // queued, never `at_once`: it goes with the attack batch
    Ok(())
}
