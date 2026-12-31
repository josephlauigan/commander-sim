//! Karn, Gilded Guardian (`karn_gilded`): the self-deck backup win. With Laboratory Maniac or Jace, Wielder of Mysteries
//! on the battlefield ("If you would draw a card while your library has no cards in it, you win the game instead":
//! `engine::repl::labman`, read by `zones::draw`), Demonic Consultation or Tainted Pact exiles the whole library and the
//! next draw wins. Mill is the deck's main plan; this is the backup, so the line is offered only when it wins now.
//!
//! The Oracle line of the Tymna/Thrasios deck ("Thassa's Oracle + Demonic Consultation / Tainted Pact" in `combos::BASE`,
//! `t6_combos_extra::cast_exiler`) is not touched and does not read anything here: its casts resolve as they always did.
//! The exile spells' own resolution (`resolve_exile_spell`, a `resolve` hook, so a copy of the spell and a stack rebuilt by the
//! look-ahead inside the cast resolve it too) acts only while `Game::exile_intent` names the resolving player and the card:
//! `run_line` sets it around the cast of this line's exile spell and restores it on every way out. `Player::combo_turn`
//! is only the once-a-turn record of an attempt. A cast outside the line (a flashback grant, a plain cast, a changed
//! controller) resolves as it always did: nothing.
//!
//! **The AI line** (a `hand_options` entry of both cards, offered in the AI's own main phases at utility
//! `LINE_UTILITY`; the choice among the cards of the line is `best_plan`):
//! - the outlet is live: `repl::labman`, so on the battlefield, not phased out, abilities not lost;
//! - the library is not empty, and not every opponent's library is already empty (then the mill route's win is forced at
//!   their next draw and the line risks the outlet for nothing);
//! - an exile spell in the real hand (`values::hand_proper`: a staged exile card is not one): Demonic Consultation, or
//!   Tainted Pact when no two cards of the library share a name; cheapest first, the first that works;
//! - a winning draw in the same main phase: Jace's +1 (no mana, and not under an ability lock: Pithing Needle, Phyrexian
//!   Revoker, `cardcode::ability_locked`), else Brainstorm or Visions of Beyond (the real hand);
//! - the whole line is played on an unopposed copy of the game (as the line planner plays its own: `plan_for`, no
//!   look-ahead, a budget of engine steps; the opponents' hands are Islands besides) and the copy ends with p the winner:
//!   that checks locks, Chalice of the Void and the like (`castable`), and that the mana pays for both spells together, as
//!   the engine would pay them. Nothing hidden that the table holds or may draw is read: its priority responses are suppressed
//!   (`plan_for`), and its hands and libraries are Islands in the copy (their sizes kept), so a card it draws there (Rhystic
//!   Study, a cast trigger) is no hidden card and nothing unseen can reach a hand-response hook. What the table would
//!   answer with cards the AI cannot see is the real cast's risk, not the preflight's question. The AI's own library is
//!   left as it is (Pact's duplicate check reads it).
//!
//! The table's answer: with a live outlet both exile spells are win spells (`spell_imp`, 9, read from the board only), and
//! Brainstorm and Visions of Beyond are with an empty library, so the AI opponents' counter decisions get their window.
//!
//! I chose the draw spell in the same main phase over casting the exile spell in the upkeep: the whole line runs in one
//! priority passage of the AI's own turn, every card is checked at the moment it is cast, and the table gets one answer
//! window on the draw spell, no more than it gets in the upkeep before the draw step. Stroke of Genius is not used:
//! its compiled text draws for "target player", which the engine aims at an opponent for the AI.
//!
//! **At resolution** the outlet is read again: with it, the library is exiled (Consultation names a card that is not in
//! it, Pact declines every card); without it (removed in response) Pact takes the first card and stops, and Consultation
//! names the best card of its library by worth, chosen from the set of cards (never from their order, which it does not
//! know) before the six are exiled: the card may be among the six, and then the library goes with it. The line ends. After a
//! counter the game is read again before the draw is given up on: a copy of the spell (Jin-Gitaxias) may have exiled the
//! library. The two cards are never cast any other way in this deck: a plan row holds them at cast value 0.
//!
//! A person casting either card is handled by `human::thanos::resolve_spell` (they name the card, or decline each
//! card), which does not depend on this file.
//!
//! Limits: the line needs the draw in the same main phase (a game with an outlet and no draw spell waits for the draw
//! step by itself: the line is not started); Karn's own enter draw and a draw step are not used as the winning draw; an
//! opponent's response to the draw spell that removes the outlet leaves the AI to draw from an empty library, as at the
//! table (the AI casts no protection for the line).

use crate::cards::CardDb;
use crate::engine::cast::castable;
use crate::engine::mana::{Source, can_pay_price, cost_of, mana_units, pay_price, plan_pay, units_after_cast};
use crate::engine::repl;
use crate::engine::tutors::card_worth;
use crate::engine::values::hand_proper;
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game, Step};
use crate::sym::Sym;

pub const CONSULT: &str = "Demonic Consultation";
pub const PACT: &str = "Tainted Pact";
const BRAINSTORM: &str = "Brainstorm";
const VISIONS: &str = "Visions of Beyond";
const JACE: &str = "Jace, Wielder of Mysteries";
/// engine steps the dry run may take (the line planner's own budget for a play)
const DRY_WORK: u64 = 4_000;
/// the line's name, for the once-a-turn mark (`Player::combo_turn`)
pub const LINE: &str = "self-deck win (Laboratory Maniac or Jace, Demonic Consultation or Tainted Pact)";

/// PROVISIONAL: the importance of a spell that wins the game if it resolves, as the table's counter decisions read it
const WIN_IMP: f64 = 9.0;
/// PROVISIONAL: the line's utility among the main-phase options: above the Breach line's 15, since it wins this turn
pub const LINE_UTILITY: f64 = 20.0;
/// cards exiled before Demonic Consultation starts to reveal
const CONSULT_SIX: usize = 6;

fn name(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

// ------------------------------------------------------------------ the two cards' effects
/// Demonic Consultation: exile the top six cards, then reveal from the top until a card named `named` is revealed, put it
/// into the hand and exile the other revealed cards. `named` None: a name that is not in the library, so all of it is
/// exiled. The top of a library is its last card.
pub fn consultation(g: &mut Game, p: PlayerId, named: Option<&str>) {
    let mut exiled = 0;
    for _ in 0..CONSULT_SIX {
        let Some(c) = g.player_mut(p).library.pop() else { break };
        g.player_mut(p).exile.push(c);
        exiled += 1;
    }
    while let Some(c) = g.player_mut(p).library.pop() {
        if named.is_some_and(|n| name(g, c) == n) {
            g.player_mut(p).hand.push(c);
            crate::glog!(g, "    Demonic Consultation: {exiled} cards exiled, {} into hand", name(g, c));
            return;
        }
        g.player_mut(p).exile.push(c);
        exiled += 1;
    }
    crate::glog!(g, "    Demonic Consultation: {exiled} cards exiled, the library is empty");
}

/// Tainted Pact: exile the top card; the AI puts it into its hand when `take`, else declines it; repeat until a card was
/// put into the hand, two exiled cards share a name or the library is empty.
pub fn pact(g: &mut Game, p: PlayerId, take: bool) {
    let mut seen: Vec<String> = vec![];
    while let Some(c) = g.player_mut(p).library.pop() {
        g.player_mut(p).exile.push(c);
        let n = name(g, c).to_string();
        if seen.contains(&n) {
            crate::glog!(g, "    Tainted Pact exiles a second {n}: it ends ({} cards exiled)", seen.len() + 1);
            return;
        }
        seen.push(n.clone());
        if take {
            let pl = g.player_mut(p);
            if let Some(i) = pl.exile.iter().rposition(|&x| x == c) {
                pl.exile.remove(i);
            }
            pl.hand.push(c);
            crate::glog!(g, "    Tainted Pact: {n} into hand");
            return;
        }
    }
    crate::glog!(g, "    Tainted Pact: the library is empty ({} cards exiled)", seen.len());
}

/// the card the AI names with Demonic Consultation when the outlet is gone: the best card of its library by `card_worth`. The
/// name is chosen before the six cards are exiled and from what the player knows (its deck list less the cards it has seen
/// elsewhere: the SET of names in the library), never from the order of the library, which it does not know: the card named
/// can be one of the six, and then the rest of the library follows it. Ties go to the first name alphabetically. None for an
/// empty library.
fn name_to_find(g: &Game, p: PlayerId) -> Option<String> {
    let mut names: Vec<(&str, f64)> =
        g.player(p).library.iter().map(|&c| (name(g, c), card_worth(g, p, c, false))).collect();
    names.sort_by(|a, b| a.0.cmp(b.0));
    names.dedup_by(|a, b| a.0 == b.0);
    names.into_iter().max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(a.0))).map(|(n, _)| n.to_string())
}

/// the effect of the exile spell `consult` (Consultation, else Pact) as it resolves for the AI: the outlet is read now
fn resolve_exiler(g: &mut Game, p: PlayerId, consult: bool) {
    let live = super::library_out::outlet_live(g, p);
    if !live {
        crate::glog!(g, "    {}'s outlet is gone: the library is not exiled", g.player(p).name);
    }
    if consult {
        let named = if live { None } else { name_to_find(g, p) };
        crate::glog!(
            g,
            "    {} names {}",
            g.player(p).name,
            named.as_deref().unwrap_or("a card that is not in the library")
        );
        consultation(g, p, named.as_deref());
    } else {
        pact(g, p, !live);
    }
}

// ------------------------------------------------------------------ the plan
#[derive(Clone, Copy, Debug, PartialEq)]
enum Draw {
    /// Jace's +1: mill two, draw
    Jace(PermId),
    /// Brainstorm or Visions of Beyond in the real hand
    Spell(CardId),
}

#[derive(Clone, Copy, Debug)]
struct Plan {
    exiler: CardId,
    draw: Draw,
}

fn cost_key(g: &Game, p: PlayerId, c: CardId) -> usize {
    let (gn, pips) = cost_of(g, p, c);
    gn as usize + pips.chars().count()
}

/// the conditions that need no card: the AI's own main phase with an empty stack, a live outlet, a library to exile, and an
/// opponent still to beat by other means than a mill that is already forced
fn gate(g: &Game, p: PlayerId) -> bool {
    let turns = g.player(p).turns;
    g.active == Some(p)
        && matches!(g.step, Step::Main1 | Step::Main2)
        && g.stack.is_empty()
        && !g.over
        && g.player(p).alive
        && !g.player(p).library.is_empty()
        && g.player(p).combo_turn != Some((turns, LINE))
        && repl::labman(g, p)
        && g.opps(p).any(|q| g.player(q).alive && !g.player(q).library.is_empty())
}

/// the exile spells p could cast now, cheapest first (Consultation before Pact): Pact only with no repeated name in the library
pub(crate) fn exilers(g: &Game, p: PlayerId) -> Vec<CardId> {
    let mut v: Vec<CardId> = hand_proper(g, p)
        .into_iter()
        .filter(|&c| matches!(name(g, c), CONSULT | PACT) && castable(g, p, c, "hand"))
        .filter(|&c| {
            name(g, c) != PACT || {
                let mut names: Vec<&str> = g.player(p).library.iter().map(|&x| name(g, x)).collect();
                names.sort_unstable();
                names.windows(2).all(|w| w[0] != w[1])
            }
        })
        .collect();
    v.sort_by_key(|&c| (cost_key(g, p, c), name(g, c) == PACT));
    v
}

/// the draws p could make now, the free one first: Jace's +1 (its use is checked when it is run), then the cheapest draw spell
fn draws(g: &Game, p: PlayerId) -> Vec<Draw> {
    let mut v: Vec<Draw> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf
                && !x.phased
                && !x.neutered
                && x.cd.is_some_and(|c| name(g, c) == JACE)
                && !crate::cardcode::ability_locked(g, m, p) // Pithing Needle, Phyrexian Revoker, Arrest ...
        })
        .map(Draw::Jace)
        .collect();
    let mut spells: Vec<CardId> = hand_proper(g, p)
        .into_iter()
        .filter(|&c| matches!(name(g, c), BRAINSTORM | VISIONS) && castable(g, p, c, "hand"))
        .collect();
    spells.sort_by_key(|&c| cost_key(g, p, c));
    v.extend(spells.into_iter().map(Draw::Spell));
    v
}

/// Jace's +1 through his own options (loyalty, once a turn, locks), as the AI would pick it. False if it cannot be used.
fn jace_plus(g: &mut Game, m: PermId, p: PlayerId) -> Res<bool> {
    if crate::cardcode::ability_locked(g, m, p) {
        return Ok(false); // the lock the options hook of a permanent is behind (`brain::hook_options`)
    }
    for o in crate::impls::common::walker_options(g, m, p, Some(false))? {
        if o.label.ends_with("+1")
            && let Some(Action::Ability { src, f, arg }) = o.act
        {
            return f(g, src, p, arg);
        }
    }
    Ok(false)
}

/// the permanents to keep untapped while `first` is paid so that `second` can be paid afterwards (the engine pays the generic
/// part of a cost with whichever source it ranks first, which can be the only source of the next spell's colour). Empty when
/// the natural payment leaves `second` payable, None when no reservation does. Only the colour of `second` needs protecting
/// (generic mana is the same from any source), so only sets of as many sources as it has coloured pips are tried (one source
/// for Brainstorm and Visions of Beyond: n sets for n sources), and a set is good when `first` can be paid from the rest and
/// `second` then from the set together with what `first` leaves: the way `cast_spell` pays. Only lands and permanents can be
/// held back. The cases this does not model (mana restricted to a spell type, a source that makes more than it is asked for,
/// a per-spell tax that changes the price of `second` once `first` is cast) decline the line: the dry run, which pays for real,
/// is the authority.
fn hold_back(g: &Game, p: PlayerId, first: CardId, second: CardId) -> Option<Vec<PermId>> {
    let units = mana_units(g, p, false);
    let (g2, p2) = cost_of(g, p, second);
    if units_after_cast(g, p, first, &units).is_some_and(|left| plan_pay(g, &left, g2, &p2).is_some()) {
        return Some(vec![]);
    }
    let held: Vec<usize> =
        (0..units.len()).filter(|&i| matches!(units[i].src, Source::Land(_) | Source::Perm(_))).collect();
    let mut sets: Vec<Vec<usize>> = vec![vec![]]; // lists of places in `held`, increasing
    for _ in 0..p2.chars().count() {
        let mut next = vec![];
        for set in &sets {
            let from = set.last().map_or(0, |&k| k + 1);
            next.extend((from..held.len()).map(|k| set.iter().copied().chain([k]).collect::<Vec<usize>>()));
        }
        for set in &next {
            let chosen: Vec<usize> = set.iter().map(|&k| held[k]).collect();
            let rest: Vec<_> = units.iter().enumerate().filter(|(i, _)| !chosen.contains(i)).map(|(_, u)| *u).collect();
            let Some(left) = units_after_cast(g, p, first, &rest) else { continue };
            let mut for_second: Vec<_> = chosen.iter().map(|&i| units[i]).collect();
            for_second.extend(left);
            if plan_pay(g, &for_second, g2, &p2).is_some() {
                return Some(
                    chosen
                        .iter()
                        .filter_map(|&i| match units[i].src {
                            Source::Land(m) | Source::Perm(m) => Some(m),
                            _ => None,
                        })
                        .collect(),
                );
            }
        }
        sets = next;
    }
    None
}

/// pay for and cast a spell of the line from the hand, the permanents in `keep` left untapped for the next one; false if it
/// cannot be paid or cast now, or was countered
fn cast_spell(g: &mut Game, p: PlayerId, c: CardId, keep: &[PermId]) -> Res<bool> {
    if !hand_proper(g, p).contains(&c) || !castable(g, p, c, "hand") {
        return Ok(false);
    }
    let (gn, pips) = cost_of(g, p, c);
    if !can_pay_price(g, p, c, gn, &pips, false) {
        return Ok(false);
    }
    let pay = |h: &mut Game| {
        for &m in keep {
            h.perm_mut(m).tapped = true; // out of reach of the payment
        }
        let paid = pay_price(h, p, c, gn, &pips, false);
        for &m in keep {
            h.perm_mut(m).tapped = false;
        }
        paid
    };
    Ok(crate::engine::cast::cast_held(g, p, c, "hand", "hand", Ctx::default(), pay)?.resolved())
}

/// play the line: the exile spell (its effect is the spell's own resolution, `resolve_exile_spell`, also for a copy of it),
/// then the draw if the library is empty with the outlet still out. True when something happened (the turn's state
/// changed); the winner is read from the game. Each spell goes through the normal counter window.
fn run_line(g: &mut Game, p: PlayerId, plan: Plan) -> Res<bool> {
    let keep = match plan.draw {
        Draw::Spell(d) => match hold_back(g, p, plan.exiler, d) {
            Some(keep) => keep,
            None => return Ok(false), // the mana pays for one of the two spells only
        },
        Draw::Jace(_) => vec![],
    };
    // the intent of the resolution hook, for the cast of the exile spell only (and so for a copy of it and a rebuilt stack
    // made inside it): restored on every way out of the cast
    let prev = g.exile_intent.replace((p, plan.exiler));
    let cast = cast_spell(g, p, plan.exiler, &keep);
    g.exile_intent = prev;
    let cast = cast?;
    if !cast && hand_proper(g, p).contains(&plan.exiler) {
        return Ok(false); // not payable or not castable: nothing happened
    }
    // countered or not, the game decides: a copy of the spell (Jin-Gitaxias) may have exiled the library, and the outlet may be gone
    if g.over || !g.player(p).alive || !repl::labman(g, p) || !g.player(p).library.is_empty() {
        return Ok(true);
    }
    match plan.draw {
        Draw::Jace(_) => {
            // the Jace now on the battlefield (the one of the plan may have been blinked in response)
            if let Some(Draw::Jace(m)) = draws(g, p).into_iter().find(|d| matches!(d, Draw::Jace(_))) {
                jace_plus(g, m, p)?;
            }
        }
        Draw::Spell(c) => {
            cast_spell(g, p, c, &[])?;
        }
    }
    Ok(true)
}

/// the whole line on a copy of the game where the opponents have no cards to answer with: does p win?
fn dry_run(g: &mut Game, p: PlayerId, plan: Plan) -> bool {
    // an unopposed copy, as the line planner plays its own (`planner::copy`): no look-ahead, nobody but p takes priority, and
    // its own budget of engine steps (an `OutOfWork` is no offer). The preflight is of locks, counters on the table and mana;
    // what the table would answer with cards the AI cannot see is the real cast's risk, not its question. Opponents' hands
    // are Islands besides, so nothing of theirs is read.
    let mut g2 = crate::ai::search::clone(g);
    g2.in_search = true;
    g2.plan_for = Some(p);
    g2.board_cap = None;
    g2.work_cap = g2.work + DRY_WORK;
    let island = g2.db.id("Island").unwrap();
    for q in g2.opps(p).collect::<Vec<_>>() {
        let n = g2.player(q).hand.len();
        g2.player_mut(q).hand = vec![island; n];
        // their libraries too (their size kept): a card drawn during the copy (Rhystic Study, a cast trigger) is then no hidden
        // card, so nothing unseen reaches a hand-response hook (`cast::on_cast`, `hand_opp_cast`: a Twincast-like)
        let l = g2.player(q).library.len();
        g2.player_mut(q).library = vec![island; l];
    }
    run_line(&mut g2, p, plan).is_ok() && g2.winner == Some(p)
}

/// the first plan (exile spell cheapest first, then the draw) whose dry run wins
fn best_plan(g: &mut Game, p: PlayerId) -> Option<Plan> {
    if !gate(g, p) {
        return None;
    }
    let (ex, dr) = (exilers(g, p), draws(g, p));
    for &exiler in &ex {
        for &draw in &dr {
            let plan = Plan { exiler, draw };
            if dry_run(g, p, plan) {
                return Some(plan);
            }
        }
    }
    None
}

/// the `hand_options` of Demonic Consultation and Tainted Pact: the line, offered by the card the plan casts
fn exiler_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    // the AI's plan menu: a person's seat is not offered it (their cast menu would list it beside the plain cast)
    if post.is_none() || crate::human::is_human(g, p) || !gate(g, p) {
        return Ok(vec![]);
    }
    match best_plan(g, p) {
        Some(plan) if plan.exiler == c => Ok(vec![Opt {
            utility: LINE_UTILITY,
            label: format!("self-deck win: {}", name(g, c)),
            act: Some(Action::Plan { f: line_go, arg: 0 }),
        }]),
        _ => Ok(vec![]),
    }
}

/// the option's action: the plan is made again from the game as it is (no card id is carried from the offer)
fn line_go(g: &mut Game, p: PlayerId, _arg: i64) -> Res<bool> {
    let Some(plan) = best_plan(g, p) else { return Ok(false) };
    let turns = g.player(p).turns;
    let pl = g.player_mut(p);
    pl.combo_turn = Some((turns, LINE));
    pl.stat("selfdeck_line", 1);
    pl.milestone.entry("combo").or_insert(turns);
    crate::glog!(g, "  {} goes for the self-deck win ({})", g.player(p).name, name(g, plan.exiler));
    let r = run_line(g, p, plan)?;
    if g.over && g.winner == Some(p) {
        g.player_mut(p).stat("selfdeck_win", 1);
    }
    Ok(r)
}

/// the AI p resolves another player's exile spell (Commandeer): it gets a card out of it at the least risk to its own
/// library. Tainted Pact: the top card. Consultation must name a card: the one with the most copies in the library.
fn taken_exiler(g: &mut Game, p: PlayerId, consult: bool) {
    if !consult {
        return pact(g, p, true);
    }
    let mut copies: std::collections::BTreeMap<&str, u32> = Default::default();
    for &c in &g.player(p).library {
        *copies.entry(name(g, c)).or_default() += 1;
    }
    let named = copies.into_iter().max_by(|a, b| a.1.cmp(&b.1).then(b.0.cmp(a.0))).map(|(n, _)| n.to_string());
    consultation(g, p, named.as_deref());
}

// ------------------------------------------------------------------ the spells' own resolution and importance
/// `resolve` of Demonic Consultation and Tainted Pact for an AI seat (a person's is `human::thanos::resolve_spell`, which runs
/// first): it is the spell's own resolution, so a copy of the spell (Jin-Gitaxias, Progress Tyrant) and a stack rebuilt by the
/// look-ahead inside the cast resolve it too. It acts while `Game::exile_intent` names this controller and this card, which
/// `run_line` sets around the cast of the exile spell of this line, and for an AI that took another player's spell
/// (`taken_exiler`); its caster's other casts (the Oracle combo, a flashback grant) resolve as they always did: nothing.
fn resolve_exile_spell(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    if g.exile_intent == Some((p, c)) {
        resolve_exiler(g, p, name(g, c) == CONSULT);
    } else if ctx.owner.is_some_and(|o| o != p) {
        taken_exiler(g, p, name(g, c) == CONSULT);
    }
    Ok("gy")
}

/// how much the table wants to counter Demonic Consultation or Tainted Pact (`spell_imp`): with a live outlet its caster's next
/// draw wins (a win spell: 9), else nothing, as before the spells had a resolution. Only public state is read: the battlefield
fn exile_imp(g: &Game, p: PlayerId, _c: CardId) -> f64 {
    if super::library_out::outlet_live(g, p) { WIN_IMP } else { 0.0 }
}

/// the same for Brainstorm and Visions of Beyond (`spell_imp`): with a live outlet and an empty library the draw wins; else the
/// generic 4.0 that a hand-written draw spell has (`pool::spell_importance_generic`)
fn draw_imp(g: &Game, p: PlayerId, _c: CardId) -> f64 {
    if repl::labman(g, p) && g.player(p).library.is_empty() { WIN_IMP } else { 4.0 }
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    for n in [CONSULT, PACT] {
        let c = r.card(db, n)?;
        c.hand_options = Some(exiler_options);
        c.resolve = Some(resolve_exile_spell);
        c.spell_imp = Some(exile_imp);
    }
    for n in [BRAINSTORM, VISIONS] {
        r.card(db, n)?.spell_imp = Some(draw_imp);
    }
    Ok(())
}
