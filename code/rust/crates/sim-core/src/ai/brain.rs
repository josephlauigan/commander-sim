//! The heuristic AI (Python's `ai/brain.py`): probabilistic, board-reading decisions.
//!
//! How a decision is made:
//! 1. read the board (`Situation`): turn, mana, hand, how much damage is pointed at me, who is leading, whether an
//!    opponent is close to a combo, what my opponents probably hold (from public information only);
//! 2. list every legal play with a utility (a score on a ~0-10 scale);
//! 3. turn the utilities into a probability distribution (softmax with a temperature) and sample a play: higher
//!    scores are more likely, not certain;
//! 4. make the play, re-read the board, and repeat until the AI samples "stop here" (hold up mana) or nothing legal
//!    is left.
//!
//! The temperature sets how human the AI is: low is near-optimal and predictable, high is looser. Each deck also has
//! a play style (aggression, caution) that shifts the utilities.

use super::{act, decks, explain, gumbel_order, is_main, pool, sample, search, sig, style, temp};
use super::{hand_key, jd_deck}; // --- phase4-hand-off
use crate::cards::Types;
use crate::engine::altcost;
use crate::engine::cast::{additional_cost, cast_card, castable, mv_for_x_mana, pact_affordable};
use crate::engine::combat::double_strike;
use crate::engine::cost::Cost;
use crate::engine::life::lose_life;
use crate::engine::mana::{
    can_pay, can_pay_price, can_pay_spell, cost_of, cost_of_x, mana_units, pay_spell, phyrexian_life, seq_cost, total_mana,
    total_mana_spell,
};
use crate::engine::removal::legal_targets;
use crate::engine::reserve::{self, Held};
use crate::engine::stack::free_counter;
use crate::engine::values::{commander_out, epow, etgh, has, pval, shielded, threat, untargetable};
use crate::engine::zones::{die, draw, max_by, min_by, sac_worth};
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::split;
use crate::impls::t45_chulane_kinnan::{winnower_x, winnower_x_ok};
use crate::pysum::PySum;
use crate::state::{Ctx, Game};
use crate::sym::{Sym, intern};
use crate::tag::Tag;

// ------------------------------------------------------------------ opponent model
/// brain.prob_holding: P(opponent q holds at least one card matching pred), from public information only: their
/// decklist minus the copies already seen (graveyard, exile, battlefield).
pub fn prob_holding(g: &Game, q: PlayerId, pred: impl Fn(CardId) -> bool) -> f64 {
    let pl = g.player(q);
    if pl.hand.is_empty() {
        return 0.0;
    }
    let mut total = pl.deck_names.iter().filter(|&&c| pred(c)).count();
    for c in pl.commanders() {
        if !pl.deck_names.contains(&c) && pred(c) {
            total += 1;
        }
    }
    let seen = pl.gy.iter().chain(pl.exile.iter()).filter(|&&c| pred(c)).count()
        + pl.perms.iter().filter(|&&m| g.perm(m).cd.is_some_and(&pred)).count();
    let left = total.saturating_sub(seen);
    let unknown = pl.library.len() + pl.hand.len();
    if left == 0 || unknown == 0 {
        return 0.0;
    }
    let d = (left as f64 / unknown as f64).min(1.0);
    1.0 - (1.0 - d).powi(pl.hand.len() as i32)
}

/// brain.open_mana: q's untapped mana (of one colour: all of it if any source makes that colour, else 0)
pub fn open_mana(g: &Game, q: PlayerId, colour: Option<char>) -> u32 {
    let us = mana_units(g, q, false);
    let tot: u32 = us.iter().map(|u| crate::engine::mana::net_amt(g, &us, u)).sum();
    match colour {
        None => tot,
        Some(ch) if us.iter().any(|u| u.colours().has(ch)) => tot,
        Some(_) => 0,
    }
}

fn is_counter(g: &Game, c: CardId) -> bool {
    g.db.get(c).tag(Tag::Ctr)
}

fn is_instant_removal(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    d.instant && d.tag(Tag::Rem)
}

/// brain.counter_risk: P(my next important spell gets countered)
pub fn counter_risk(g: &Game, p: PlayerId) -> f64 {
    let mut miss = 1.0;
    for q in g.opps(p) {
        let ph = prob_holding(g, q, |c| is_counter(g, c));
        if ph == 0.0 {
            continue;
        }
        let up = open_mana(g, q, Some('U'));
        let mut can = if up >= 2 {
            1.0
        } else if up >= 1 {
            0.4
        } else {
            0.0
        };
        if g.player(q).deck_names.iter().any(|&c| is_counter(g, c) && free_counter(g, q, c)) {
            can = f64::max(can, 0.25);
        }
        miss *= 1.0 - ph * can * 0.85;
    }
    1.0 - miss
}

/// brain.removal_risk: P(an opponent answers my best threat at instant speed this cycle)
pub fn removal_risk(g: &Game, p: PlayerId) -> f64 {
    let mut miss = 1.0;
    for q in g.opps(p) {
        let ph = prob_holding(g, q, |c| is_instant_removal(g, c));
        if ph > 0.0 && open_mana(g, q, None) >= 2 {
            miss *= 1.0 - ph * 0.8;
        }
    }
    1.0 - miss
}

// ------------------------------------------------------------------ board reading
/// brain.Situation: the board as one player reads it
#[derive(Debug, Clone)]
pub struct Situation {
    pub turn: u32,
    pub opps: Vec<PlayerId>,
    pub mana: u32,
    pub hand: usize,
    pub lands_in_hand: usize,
    pub threat: Vec<(PlayerId, f64)>,
    pub leader: Option<PlayerId>,
    pub max_threat: f64,
    /// damage the table could swing at me (fliers in full, ground creatures at 0.6, shared among its targets)
    pub incoming: f64,
    /// incoming against my life
    pub danger: f64,
    pub combo_near: bool,
    /// an opponent's commander on the battlefield is a piece of a catalogued combo (Heliod with Walking Ballista, Kinnan,
    /// Urza): the table keeps an answer up, as real tables do, without seeing the hand
    pub cmdr_combo: bool,
    pub ctr_risk: f64,
}

impl Situation {
    pub fn new(g: &Game, p: PlayerId) -> Situation {
        let pl = g.player(p);
        let opps: Vec<PlayerId> = g.opps(p).collect();
        let t6 = crate::impls::t6_plans::is_t6(g, p);
        let threat: Vec<(PlayerId, f64)> = opps
            .iter()
            .map(|&q| (q, threat(g, p, q) + if t6 { super::t6_table::threat_bonus(g, q) } else { 0.0 }))
            .collect();
        let leader = max_by(&threat, |x| x.1).map(|x| x.0);
        let max_threat =
            if threat.is_empty() { 0.0 } else { threat.iter().map(|x| x.1).fold(f64::NEG_INFINITY, f64::max) };
        let mut inc = 0.0;
        for &q in &opps {
            let share = 1.0 / g.opps(q).count().max(1) as f64;
            let mon_q = crate::impls::marchesa::monument_live(g, q);
            for &m in &g.player(q).perms {
                let x = g.perm(m);
                if g.is_creature(m) && !x.noatk && !x.phased {
                    let reach = if x.fly || (mon_q && crate::dsl::has_kw(g, m, "flying")) { 1.0 } else { 0.6 } * share;
                    let ph = crate::engine::combat::poison_hit(g, m);
                    // --- c3: infect damage is poison: each counter is worth the share of life that ten kill
                    let life_pow = if crate::engine::combat::kw(g, m, "infect") { 0 } else { epow(g, m) };
                    inc += life_pow as f64 * reach;
                    if ph > 0 && crate::engine::repl::poison_ok(g, p) {
                        inc += ph as f64 * pl.life.max(1) as f64 / (10 - pl.poison as i32).max(1) as f64 * reach;
                    }
                }
            }
        }
        // a Tier 6 deck reads the archenemy; any other deck an opponent with half of a catalogued combo on the table
        // (public pieces only), so it keeps a counter and its mana for the combo (--- engine-followups, 2026-11-06)
        let combo_near = if t6 {
            super::t6_table::archenemy(g, p).is_some_and(|a| a.1 >= super::t6_table::NEAR)
        } else {
            near_combo_table(g, p)
        };
        let cmdr_combo = opps.iter().any(|&q| {
            g.player(q).perms.iter().any(|&m| {
                let x = g.perm(m);
                x.is_cmd && !x.phased && x.cd.is_some_and(|c| crate::cardcode::is_combo_piece(g, c))
            })
        });
        Situation {
            turn: pl.turns,
            mana: total_mana(g, p, false),
            hand: pl.hand.len(),
            lands_in_hand: pl.hand.iter().filter(|&&c| g.db.get(c).land).count(),
            leader,
            max_threat,
            incoming: inc,
            danger: inc / pl.life.max(1) as f64,
            combo_near,
            cmdr_combo,
            ctr_risk: counter_risk(g, p),
            threat,
            opps,
        }
    }
}

/// brain.HELD: cards worth keeping mana up for (counters that cost mana, protection)
fn held(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    (d.tag(Tag::Ctr) && !d.tag(Tag::Free)) || matches!(d.tags.str(Tag::Prot), Some("hi" | "phase" | "indes" | "blink"))
}

/// removal that can answer a combo piece in response (`combos::interrupted` casts it): an instant, or one with flash
fn instant_removal(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    d.tags.str(Tag::Rem).is_some() && (d.instant || d.tag(Tag::Flash))
}

/// p can pay what casting c costs now (`cost_of`: taxes such as Thorn of Amethyst included), not only its printed cost
fn can_pay_now(g: &Game, p: PlayerId, c: CardId) -> bool {
    let (cg, cp) = cost_of(g, p, c).parts();
    can_pay_price(g, p, c, cg, &cp, false)
}

/// --- engine-followups: an opponent of p with half or more of a catalogued combo's pieces on the table (public
/// pieces only, `combos::public_progress`)
pub fn near_combo_table(g: &Game, p: PlayerId) -> bool {
    g.opps(p).any(|q| crate::impls::combos::public_progress(g, q) >= crate::impls::combos::PUBLIC_NEAR)
}

/// an opponent of p has a commander on the battlefield that is a piece of a catalogued combo (Kinnan, Urza, Heliod)
pub fn combo_commander_out(g: &Game, p: PlayerId) -> bool {
    g.opps(p).any(|q| {
        g.player(q).perms.iter().any(|&m| {
            let x = g.perm(m);
            x.is_cmd && !x.phased && x.cd.is_some_and(|c| crate::cardcode::is_combo_piece(g, c))
        })
    })
}

/// brain.hold_value: the card the AI wants to keep mana up for, and how much
pub fn hold_value(g: &Game, p: PlayerId, s: &Situation) -> (Option<CardId>, f64) {
    let pl = g.player(p);
    // --- t6-ai-b: instant removal is held for an opposing commander that is a combo piece, but a Tier 6 table always
    // has Kinnan, Thrasios or Tymna out: a Tier 6 deck reads the archenemy (`combo_near`) alone, as the rest of its
    // `near` does
    let cmdr_removal = if crate::impls::t6_plans::is_t6(g, p) { s.combo_near } else { s.cmdr_combo };
    let held: Vec<CardId> = pl
        .hand
        .iter()
        .copied()
        .filter(|&c| {
            (held(g, c) || (cmdr_removal && instant_removal(g, c))) && !free_counter(g, p, c) && can_pay_now(g, p, c)
        })
        .collect();
    let (mut hc, mut hv) = if held.is_empty() { (None, 0.0) } else { hold_of(g, p, s, &held) };
    // Ad Nauseam is cast at the end of the turn before yours: keep its mana up when it's worth casting
    for &c in &pl.hand {
        // --- c1b-engines: Tier 6: mana is held for Ad Nauseam only while there is room to cast it (four cards under the
        // hand cap): with a full hand it is not cast (`adnaus_cast_now`), and the hold only kept the hand full
        // (--- t6-ai: JD's Sheoldred too: her list plays Ad Nauseam, and no other deck outside Tier 6 does)
        if g.db.get(c).tag(Tag::Adnaus)
            && can_pay_now(g, p, c)
            && (!(crate::impls::t6_plans::is_t6(g, p) || g.player(p).key == "sheoldred")
                || super::plans::adnaus_room(g, p) >= 4)
        {
            let v = super::plans::adnaus_prio(g, p, c) as f64 / 10.0 - 1.0;
            if v > hv {
                (hc, hv) = (Some(c), v);
            }
        }
    }
    (hc, hv)
}

/// t5-hold-b: P(an opponent answers my worthy permanent at instant speed) below which a pool deck keeps no mana up for
/// protection (`removal_risk`: an opponent that may hold instant removal and has two mana open)
const PROT_RISK_MIN: f64 = 0.25;

/// t5-hold-b: a pool deck (Tiers 1-5 outside decks): not one of JD's or Avery's decks (`is_main`, `jd_deck`) and not a
/// Tier 6 deck, whose hold rules stay as they were
fn pool_deck(g: &Game, p: PlayerId) -> bool {
    let k = g.player(p).key;
    !is_main(k) && !jd_deck(k) && !crate::impls::t6_plans::is_t6(g, p) && !g.player(p).t6
}

/// t5-hold-b: what mana kept up for protection alone is worth to a pool deck: nothing (None) unless it has a commander,
/// a combo piece or a plan file's key card on the battlefield to protect and an opponent can plausibly answer it at
/// instant speed (`removal_risk`); then it grows with that risk. The old floor held 4.8 mana on 2% of Tier 5 turns
/// (Miirym mostly) and the protection was used 5% of the time (documents/audit/realism/t5-hold-2026-11-06).
fn protection_hold(g: &Game, p: PlayerId, caution: f64) -> Option<f64> {
    let worth =
        g.player(p).perms.iter().any(|&m| g.perm(m).on_bf && !g.perm(m).phased && pool::worth_holding_for(g, p, m));
    if !worth {
        return None;
    }
    let risk = removal_risk(g, p);
    (risk >= PROT_RISK_MIN).then(|| 1.0 + 3.0 * caution * risk)
}

/// brain._hold: the cheapest held card, and how much keeping its mana up is worth
fn hold_of(g: &Game, p: PlayerId, s: &Situation, held: &[CardId]) -> (Option<CardId>, f64) {
    let pl = g.player(p);
    let c = min_by(held, |c| g.db.get(c).cmc as f64).unwrap();
    let caution = style(g, pl.key).caution;
    // --- t6-ai: a Tier 6 deck reads the archenemy alone (`combo_near`): a combo-piece commander on the table is every
    // cEDH pod's normal board, not a threat that is close to winning
    let near = if crate::impls::t6_plans::is_t6(g, p) { s.combo_near } else { s.combo_near || s.cmdr_combo };
    let mut v = 1.0 + 3.0 * caution * (s.max_threat / 20.0).min(1.0) + 2.5 * near as i32 as f64;
    if !is_main(hand_key(g, p)) {
        // outside decks: three opponents will cast something worth answering this cycle
        let n = held.iter().filter(|&&x| g.db.get(x).tag(Tag::Ctr)).count();
        let protection_only = held.iter().all(|&x| g.db.get(x).tag(Tag::Prot));
        if n == 0 && protection_only && pool_deck(g, p) {
            // t5-hold-b: protection alone has its own term, not the counter floor (instant removal keeps the floor: it
            // was cast on 32% of the turns it was held, against 5% for protection)
            let Some(pv) = protection_hold(g, p, caution) else { return (None, 0.0) };
            return (Some(c), pv - if s.turn <= 2 { 2.0 } else { 0.0 });
        }
        v = v.max(1.5 + 2.5 * caution * n.min(2) as f64);
    }
    if s.turn <= 2 {
        v -= 2.0;
    }
    (Some(c), v)
}

fn reserve_penalty(g: &Game, p: PlayerId, c: CardId, hold: Option<CardId>, hold_v: f64, near: bool) -> f64 {
    let Some(h) = hold.filter(|&h| h != c) else { return 0.0 };
    let (cg, cp) = seq_cost(g, p, &[c, h]); // c now, the held card after it
    if can_pay(g, p, cg, &cp, false) {
        return 0.0;
    }
    if near && !super::t6_table::is_ramp(g, c) {
        return 8.0f64.max(0.7 * hold_v); // an opponent is close (Tier 6, or a combo commander): no tapping out for value
    }
    0.7 * hold_v
}

// ------------------------------------------------------------------ card utilities
/// brain.draws_cards: a card that draws for its caster
pub fn draws_cards(g: &Game, c: CardId) -> bool {
    use crate::dsl::model::Ability;
    let d = g.db.get(c);
    if d.tag(Tag::Draw) {
        return true;
    }
    d.abilities.iter().any(|a| match a {
        Ability::Spell { effects } | Ability::Triggered { effects, .. } => {
            effects.iter().any(|e| e.kind == "draw" && e.who.as_deref().unwrap_or("you") == "you")
        }
        _ => false,
    })
}

/// brain.card_utility: how much p wants to cast c now (None: not now)
pub fn card_utility(g: &Game, p: PlayerId, s: &Situation, c: CardId) -> Option<f64> {
    let pl = g.player(p);
    let d = g.db.get(c);
    // The Ur-Dragon seat holds Spark Double while its Garth line is near and Garth is still to come (the seat check
    // first: no other seat reaches the rest)
    if crate::impls::t45_urdragon_combos::scion_seat(g, p)
        && &*d.name == "Spark Double"
        && s.danger < crate::impls::t45_urdragon_combos::SPARK_HOLD_DANGER
        && crate::impls::t45_urdragon_combos::spark_hold_shape(g, p)
    {
        return None;
    }
    // --- b1a: a card the plan holds (a `[[hold]]` row whose `when` holds) is cast in response, never proactively. Only
    // a card with a DSL is affected: it gets the DSL-value fallback below, the source of the proactive casts; a card
    // without one has no such value (every row of the plan files today: Teferi's Protection, Eerie Interlude)
    if (d.has_dsl() || crate::impls::draconic_visitor::piece(&d.name)) && super::plan_data::held_back(g, p, c) {
        return None;
    }
    let main = is_main(hand_key(g, p));
    let mut base = decks::deck_prio_f(g, p, c);
    // (not where an empty library is no loss, or nothing has to be kept: `draws_out` then stops the draw that would lose)
    if !main && pl.library.len() < 8 && draws_cards(g, c) && super::guards::library_reserve(g, p) > 0 {
        return None; // don't draw yourself out
    }
    if !main && d.tag(Tag::Ctr) && !d.creature {
        return None; // counters wait for a spell to counter
    }
    if (d.tag(Tag::Top) || d.tag(Tag::Seal))
        && d.instant
        && g.active == Some(p)
        && !pl.hand.iter().any(|&x| x != c && g.db.get(x).tag(Tag::Draw))
    {
        return None; // a card put on top on your own turn waits a turn: tutor at the end of theirs
    }
    if d.tag(Tag::Adnaus) && !super::plans::adnaus_cast_now(g, p) {
        return None; // Ad Nauseam waits for the end of the turn before yours, with room in the hand
    }
    if base <= 0.0 && crate::impls::t6_plans::prio(g, p, c).is_some() {
        return None; // a Tier 6 deck plan set this card to 0: it waits (no DSL-value fallback)
    }
    // --- ai-fix: C: a ritual the deck has no priority for is worth the play its mana makes possible this turn. Not on
    // a Yawgmoth's Will turn: every spell is storm for the line then, and the old value stands
    if base <= 0.0 && !pl.yawg && crate::engine::mana::ritual_out(g, p, c).is_some() {
        return ritual_utility(g, p, s, c);
    }
    // its own priority said no (or it's kept for responses): keep it
    let hand_written = g.registry.get(c).is_some_and(|i| i.prio.is_some());
    // JD's decks: a 0 from the deck's own priority is deliberate for an instant (held for responses) and for removal,
    // wipes, counters and protection (cast by the response and removal logic); the rest still gets the ability value
    // (a ritual is no answer: Dark Ritual is cast by the storm line, and from the graveyard under Yawgmoth's Will)
    let ritual = d.abilities.iter().any(
        |a| matches!(a, crate::dsl::model::Ability::Spell { effects } if effects.iter().any(|e| e.kind == "add_mana")),
    );
    let held_kind =
        !ritual && (d.instant || d.tag(Tag::Rem) || d.tag(Tag::Wipe) || d.tag(Tag::Ctr) || d.tag(Tag::Prot));
    if base <= 0.0 && d.has_dsl() && !hand_written && !(super::jd_deck(hand_key(g, p)) && held_kind) {
        base = crate::dsl::card_value(g, p, c) * 10.0;
    }
    if base <= 0.0 {
        return None;
    }
    let mut u = base / 10.0; // deck knowledge as a prior (0-9)
    let t = &d.tags;
    if t.has(Tag::Rock) || t.has(Tag::Dork) || t.has(Tag::Lr) {
        if s.lands_in_hand == 0 && s.turn <= 6 && !t.has(Tag::Moxd) {
            u += 1.5; // (Mox Diamond needs a land)
        }
        u -= 0.35 * (s.turn as f64 - 5.0).max(0.0);
    }
    if t.has(Tag::Draw) || t.has(Tag::Eng) {
        if s.hand <= 2 {
            u += 1.2;
        }
        if s.danger > 0.8 {
            u -= 0.8; // no time to durdle
        }
    }
    if d.creature && d.pow >= 2 && s.danger > 0.5 {
        u += 0.8; // bodies to block
    }
    if pl.is_commander(c) && !pl.hand.contains(&c) {
        u -= 0.35 * pl.tax_of(c) as f64; // recasting gets pricier each time (no tax from hand)
        // --- ai-table-fixes (AI_CMDRISK): and into open removal it is the other threats first
        if super::table_fixes::cmdrisk_on() && pl.tax_of(c) > 0 {
            let other = pl.hand.iter().any(|&x| x != c && !g.db.get(x).land && can_pay_now(g, p, x));
            u -= super::table_fixes::cmd_recast_penalty(g, p, c, s.danger, other);
        }
    }
    // --- c3: an outside deck casts its commander the turn it can pay for it, as players do (a first cast: no tax).
    // The sampled order left it for a later turn about two decisions in five (Tergrid 54%, Kinnan 52% of the
    // decisions that offered it chose it), so commanders came down a turn late.
    if !main && pl.is_commander(c) && !pl.hand.contains(&c) && pl.tax_of(c) == 0 && !crate::impls::t6_plans::is_t6(g, p)
    {
        u += COMMANDER_FIRST;
    }
    // --- aragorn: every spell cast with Aragorn out triggers him (3 damage per red spell, a Soldier, a scry, a pump)
    u += crate::impls::aragorn::cast_value(g, p, c);
    if (super::values::bomb_of(g, p, c) >= 5.0 || pl.is_commander(c) || base >= 70.0) && !d.land {
        u *= 1.0 - 0.35 * s.ctr_risk; // walking into open counter mana
    }
    let harm = super::guards::harm_cost(g, p, c);
    // removal with nothing worth removing is cast only for what else it does (looked up last: it reads every permanent)
    if super::guards::removal_idle(g, p, c) {
        return super::guards::other_uses(g, p, c).map(|v| u.min(v) - harm);
    }
    Some(u - harm)
}

/// --- c3: how much more an outside deck wants to cast its commander for the first time (utility points)
pub const COMMANDER_FIRST: f64 = 1.5;

// --- ai-fix: C
/// a spell a ritual makes castable is worth casting the ritual for when it has at least this utility (tutors, the
/// commander and a line count whatever their utility)
pub const RITUAL_GOOD_SPELL: f64 = 5.0;
/// how much less a ritual is worth than the play it makes possible
pub const RITUAL_DISCOUNT: f64 = 0.25;

// --- ai-fix: C
/// A ritual's utility: worth casting when the mana it nets lets p cast something this turn that it can't pay for now:
/// a catalogued line (`combos::line_enabled_by`), a tutor, its commander, or a good spell (`RITUAL_GOOD_SPELL`). It is
/// worth that play's utility less `RITUAL_DISCOUNT`, and nothing (None) otherwise: mana with nothing to spend it on is
/// lost at the end of the step, the reason Cabal Ritual, Rite of Flame and Desperate Ritual had priority 0.
pub fn ritual_utility(g: &Game, p: PlayerId, s: &Situation, c: CardId) -> Option<f64> {
    use crate::engine::mana::{mana_units, units_after_ritual};
    let u = mana_units(g, p, false);
    let after = units_after_ritual(g, p, c, &u)?;
    extra_mana_play(g, p, s, c, &u, &after).map(|(v, _)| v - RITUAL_DISCOUNT)
}

/// What the extra mana `after` has over `u` (p's units now) lets p do this turn that it can't do now, other than casting
/// `skip` (the source of the mana): the utility of the best play, and whether that play is a catalogued line
/// (`combos::line_enabled_by`). The body of `ritual_utility`, shared with Arzakon's -3 (a Black Lotus token).
pub fn extra_mana_play(
    g: &Game,
    p: PlayerId,
    s: &Situation,
    skip: CardId,
    u: &[crate::engine::mana::Unit],
    after: &[crate::engine::mana::Unit],
) -> Option<(f64, bool)> {
    use crate::engine::mana::{can_plan, ritual_net};
    let mut best = crate::impls::combos::line_enabled_by(g, p, skip, after);
    let mut line = best.is_some();
    let pl = g.player(p);
    let mut cands: Vec<(CardId, &str)> = pl
        .hand
        .iter()
        .copied()
        .filter(|&x| x != skip && !g.db.get(x).land && ritual_net(g, p, x) <= 0)
        .map(|x| (x, "hand"))
        .collect();
    cands.extend(pl.cmds_in_zone().map(|x| (x, "cmd")));
    for (x, zone) in cands {
        let xg_cost = cost_of(g, p, x);
        if can_plan(g, u, xg_cost.generic(), xg_cost.pips())
            || !can_plan(g, after, xg_cost.generic(), xg_cost.pips())
            || !castable(g, p, x, zone)
        {
            continue; // payable without the extra mana, or not even with it
        }
        let d = g.db.get(x);
        let tutor = [Tag::Tut, Tag::Xtutor, Tag::Seal, Tag::Top].iter().any(|&t| d.tag(t));
        let Some(v) = card_utility(g, p, s, x) else { continue };
        if tutor || pl.is_commander(x) || v >= RITUAL_GOOD_SPELL {
            if best.is_none_or(|b| v > b) {
                line = false;
            }
            best = Some(best.map_or(v, |b: f64| b.max(v)));
        }
    }
    best.map(|v| (v, line))
}

// ------------------------------------------------------------------ generic executors
/// cards whose casting needs deck-specific choices (targets, modes, X); never cast generically (brain.SPECIAL)
const SPECIAL: [Tag; 7] = [Tag::Rean, Tag::Fill, Tag::Yawg, Tag::Avarice, Tag::Mastery, Tag::Crackle, Tag::Xdrain];
/// graveyard fillers that are plain permanents: cast normally
const CAST_FILL: [&str; 3] = ["stitcher", "tortured", "wayfinder"];
/// a creature worth more than this (pval) isn't sacrificed to pay for a spell
const SPARE_VALUE: f64 = 3.0;

pub(crate) fn special(g: &Game, c: CardId) -> bool {
    SPECIAL.iter().any(|&k| g.db.get(c).tag(k))
}

/// brain.spare_creature: the creature p would sacrifice to pay a spell's cost: the cheapest, never its commander or
/// the Army, and nothing worth more than a utility body; None: wait for a better time
pub fn spare_creature(g: &Game, p: PlayerId) -> Option<PermId> {
    let cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            crate::engine::cast::sac_candidates(g, p, "creature", None).contains(&m)
                && (!x.is_cmd || free_commander(g, m))
        })
        .collect();
    let worth = |m: PermId| if free_commander(g, m) { 0.0 } else { super::values::pval_for(g, p, m) };
    let m = min_by(&cands, worth)?;
    (worth(m) <= SPARE_VALUE).then_some(m)
}

/// --- c1-t6-lines: the creature a planned tutor sacrifices when `spare_creature` finds none worth giving. The line planner
/// chose this tutor (`Player::plan_tutor` is set only around its cast) because the cards it finds finish a line, so any
/// creature will do, the commander too (it is recast for the tax): a pilot one tutor from the win sacrifices Tymna to
/// Diabolic Intent. The cheapest non-commander first.
pub fn planned_fodder(g: &Game, p: PlayerId) -> Option<PermId> {
    g.player(p).plan_tutor?;
    let cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| crate::engine::cast::sac_candidates(g, p, "creature", None).contains(&m))
        .collect();
    let worth = |m: PermId| super::values::pval_for(g, p, m) + if g.perm(m).is_cmd { 100.0 } else { 0.0 };
    min_by(&cands, worth)
}

/// a commander with mana value 0 (Rograkh, Son of Rohgahh): it is recast for the commander tax alone, so real decks
/// sacrifice it freely (Diabolic Intent's fodder in Rograkh/Silas lists), where a costed commander stays protected
fn free_commander(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.is_cmd && x.cd.is_some_and(|c| g.db.get(c).cmc == 0)
}

/// brain.do_cast: p casts c (from hand or the command zone; zone 'gy': its flashback; 'yawg': from the graveyard
/// under Yawgmoth's Will). False if it can't now.
pub fn do_cast(g: &mut Game, p: PlayerId, c: CardId, zone: Option<Sym>) -> Res<bool> {
    do_cast_with(g, p, c, zone, Ctx::default())
}

/// do_cast with the spell's choices made as it is cast (a bite names its creature and target here)
pub fn do_cast_with(g: &mut Game, p: PlayerId, c: CardId, zone: Option<Sym>, ctx0: Ctx) -> Res<bool> {
    do_cast_beside(g, p, c, zone, ctx0, vec![])
}

/// do_cast_with, the mana being paid without the permanents `beside` (a line's pieces that it has still to use)
pub(crate) fn do_cast_beside(
    g: &mut Game,
    p: PlayerId,
    c: CardId,
    zone: Option<Sym>,
    ctx0: Ctx,
    beside: Vec<PermId>,
) -> Res<bool> {
    // what the spell's other cost takes is not what pays its mana (`reserve::hold_for`); the payment below ends it
    let prev = crate::engine::reserve::set_held(g, p, None);
    let r = match cast_held_back(g, p, c, zone) {
        Ok(Some(mut held)) => {
            held.perms.extend(beside);
            crate::engine::reserve::set_held(g, p, (held != Held::default()).then_some(held));
            do_cast_held(g, p, c, zone, ctx0)
        }
        Ok(None) => Ok(false),
        Err(e) => Err(e),
    };
    crate::engine::reserve::set_held(g, p, prev);
    r
}

/// does the card have an additional cost that takes something p has: a sacrifice, a discard, a tapped creature?
fn takes_something(g: &Game, c: CardId) -> bool {
    crate::engine::cast::has_extra_cost(g, c)
}

/// what the mana of p's cast of `c` must leave alone so that its additional cost can be paid after it: nothing for most
/// spells and whenever a person casts (their mana is in the pool). None: the mana would take what the cost needs, so the
/// spell is not cast
fn cast_held_back(g: &mut Game, p: PlayerId, c: CardId, zone: Option<Sym>) -> Res<Option<Held>> {
    if !takes_something(g, c) || crate::human::is_human(g, p) {
        return Ok(Some(Held::default()));
    }
    let sac = g.db.get(c).tag(Tag::Needsac).then(|| spare_creature(g, p).or_else(|| planned_fodder(g, p))).flatten();
    let cost = match zone {
        Some("gy") => crate::engine::gycast::flashback_price(g, p, c).unwrap_or_else(|| cost_of(g, p, c)),
        _ => cost_of(g, p, c),
    };
    let convoke = g.db.get(c).tag(Tag::Convoke);
    if !can_pay_spell(g, p, c, &cost, convoke) {
        return Ok(Some(Held::default())); // (it is paid some other way, or not at all)
    }
    reserve::hold_for(g, p, c, &cost, convoke, |g| {
        Ok(sac.is_none_or(|m| g.perm(m).on_bf) && additional_cost(g, p, c, true)?)
    })
}

/// What `do_cast` refuses before it pays anything, asked of an offer to cast c: an additional cost that can't be
/// paid, an Aura with no host of the AI's own, nothing to sacrifice, a spell whose own code would choose X = 0.
fn play_refuses(g: &mut Game, p: PlayerId, c: CardId, zone: Option<Sym>) -> Res<bool> {
    let db = g.db.clone();
    let d = db.get(c);
    let cast_zone = match zone {
        Some("yawg") => Some("gy"),
        Some("gyp") => None, // (its permission is read with the way it is cast under)
        Some(z) => Some(z),
        None if g.player(p).is_commander(c) && !g.player(p).hand.contains(&c) => Some("cmd"),
        None => Some("hand"),
    };
    if g.cast_checks() && cast_zone.is_some_and(|z| !castable(g, p, c, z)) {
        return Ok(true);
    }
    // (with the mana and the cost's fodder both found: a Treasure that pays is not there to be sacrificed)
    if crate::engine::cast::has_compiled_cost(g, c) && !additional_cost(g, p, c, true)?
        || cast_held_back(g, p, c, zone)?.is_none()
    {
        return Ok(true);
    }
    if let Some(spec) = crate::impls::common::cast_target_spec(g, c)
        && crate::impls::common::ai_cast_host(g, p, c, spec).is_none()
    {
        return Ok(true);
    }
    if d.tag(Tag::Needsac) && spare_creature(g, p).or_else(|| planned_fodder(g, p)).is_none() {
        return Ok(true);
    }
    let hook = g.registry.get(c).and_then(|i| i.cast_x);
    let Some(f) = hook.filter(|_| d.xcount > 0 && !d.perm && zone != Some("gy")) else { return Ok(false) };
    if d.tag(Tag::Tokx) || d.tag(Tag::Xtutor) {
        return Ok(false);
    }
    let spare = max_x(g, p, c, d.xcount, d.tag(Tag::Convoke));
    Ok(f(g, p, c, spare as u32).min(spare as u32) == 0)
}

/// the largest X (of `per` mana each) with which `cost` can still be paid for c; 0 when even that cannot
fn most_x(g: &mut Game, p: PlayerId, c: CardId, cost: &Cost, per: u32, convoke: bool) -> u32 {
    let per = per.max(1);
    let (mut low, mut high) = (0, total_mana_spell(g, p, c, convoke).saturating_add(cost.total()) / per);
    while low < high {
        let mid = low + (high - low).div_ceil(2);
        if can_pay_for(g, p, c, &cost.plus(mid.saturating_mul(per), ""), convoke) {
            low = mid;
        } else {
            high = mid - 1;
        }
    }
    low
}

fn do_cast_held(g: &mut Game, p: PlayerId, c: CardId, zone: Option<Sym>, ctx0: Ctx) -> Res<bool> {
    let db = g.db.clone();
    let d = db.get(c);
    let main = is_main(hand_key(g, p));
    // Seph FS has no reanimation plan of its own: it casts a hand-tagged reanimation spell (Dread Return) like any
    // other by its priority, and the spell resolves through seph_rean_resolve (the best creature card)
    let sephfs_rean = g.player(p).key == "sephfs" && d.tag(Tag::Rean);
    // (a reanimation spell with its own effect, Defy Death, needs nothing chosen for it)
    let own_effect = d.tag(Tag::Rean) && g.registry.get(c).is_some_and(|i| i.resolve.is_some());
    if special(g, c)
        && !d.has_dsl()
        && !(d.creature && !main)
        && !d.tags.str(Tag::Fill).is_some_and(|f| CAST_FILL.contains(&f))
        && !sephfs_rean
        && !own_effect
    {
        return Ok(false);
    }
    if crate::engine::cast::has_compiled_cost(g, c) && !additional_cost(g, p, c, true)? {
        return Ok(false);
    }
    let mut ctx0 = ctx0;
    if !crate::human::is_human(g, p)
        && crate::impls::vivi_cards::ai_own_options(g, c)
        && !crate::impls::vivi_cards::answered(&ctx0)
    {
        return Ok(false); // cast only by its own options, which make its choices
    }
    if !crate::human::is_human(g, p) {
        if super::guards::kills_caster(g, p, c, |h| do_cast_with(h, p, c, zone, ctx0.clone())) {
            return Ok(false);
        }
        // the extra turn that loses the game: decided before anything is paid
        if &*d.name == crate::impls::vivi_spells::OATH
            && !crate::impls::vivi_cards::free_choices(g, p, c, "hand", &mut ctx0)?
        {
            return Ok(false);
        }
        // a removal spell that is all data (no card code, no compiled effects) is aimed as it is cast
        let unaimed = ctx0.target.is_none() && ctx0.face.is_none();
        let data_only = !d.perm && !d.has_dsl() && g.registry.get(c).is_none_or(|i| i.resolve.is_none());
        if unaimed && data_only && d.tag(Tag::Rem) && !d.tag(Tag::Wipe) && !d.tag(Tag::Ctr) {
            ctx0.target = super::guards::removal_target(g, p, c);
            if ctx0.target.is_none() {
                ctx0.face = super::guards::lethal_face(g, p, c);
                if ctx0.face.is_none() {
                    return Ok(false);
                }
            }
        }
    }
    // --- gycast: a card in the graveyard cast under a way (Emet-Selch's trigger, Vohar, Bösium Strip): its mana cost through
    // the pipeline as any spell, what the way adds paid after the mana
    let gp = if zone == Some("gyp") { crate::engine::gycast::gyp(g, p, c) } else { None };
    if zone == Some("gyp") && gp.is_none() {
        return Ok(false);
    }
    let gy_way = match &gp {
        Some(crate::engine::gycast::Gyp::Way(w)) => Some(w.clone()),
        _ => None,
    };
    let discards = match &gy_way {
        Some(w) => match crate::engine::gycast::extra_ok(g, p, w) {
            Some(d) => d,
            None => return Ok(false),
        },
        None => vec![],
    };
    if !discards.is_empty() {
        // the cards to be discarded are not what pays the mana (a Simian Spirit Guide)
        let mut held = crate::engine::reserve::set_held(g, p, None).unwrap_or_default();
        held.cards.extend(discards.iter().copied());
        crate::engine::reserve::set_held(g, p, Some(held));
    }
    let pl = g.player(p);
    let in_hand = pl.hand.contains(&c);
    if matches!(zone, None | Some("hand")) && !in_hand && !pl.cmd_zone_of(c) {
        return Ok(false);
    }
    if zone == Some("yawg") && !pl.gy.contains(&c) {
        return Ok(false);
    }
    let zone: Sym = zone.unwrap_or(if pl.is_commander(c) && !in_hand { "cmd" } else { "hand" });
    let cast_zone: Sym = match &gp {
        Some(gp) => crate::engine::gycast::gyp_zone(gp),
        None if zone == "yawg" => "gy",
        None => zone,
    };
    if g.cast_checks() && !castable(g, p, c, cast_zone) {
        return Ok(false);
    }
    let cv = d.tag(Tag::Convoke);
    let mut fodder = None;
    if d.tag(Tag::Needsac) {
        // Diabolic Intent: sacrifice a creature as an additional cost
        fodder = crate::engine::cast::sac_fodder(g, p, "creature", None).and_then(|f| match f {
            crate::engine::cast::Fodder::Perm(m) => Some(m),
            _ => None,
        });
        if fodder.is_none() {
            return Ok(false);
        }
    }
    let fblife = d.tags.int(Tag::Fblife);
    let mut flashback_life = None;
    let mut cost = if zone == "gy" {
        if let Some(l) = fblife
            && g.player(p).life <= l + 5
        {
            return Ok(false);
        }
        // the printed flashback cost, or the card's mana cost when flashback was given until end of turn (Snapcaster Mage:
        // the cheaper when both): priced as the base of the cost pipeline, so every tax and reduction applies (601.2f)
        match crate::engine::gycast::flashback_cost(g, p, c, 0) {
            Some((quoted, life)) => {
                flashback_life = Some(life);
                quoted
            }
            None => cost_of(g, p, c),
        }
    } else {
        cost_of(g, p, c)
    };
    let mut symbol_life = flashback_life.unwrap_or_else(|| phyrexian_life(g, p, c, cost.pips()));
    // an {X} spell of the AI's own choosing is priced by `cost_of_x` at the X it casts with and paid once (a generic
    // reducer takes its {1} off the generic part that includes X; K'rrik's life comes off the pips that go unpaid):
    // X spells of outside decks (`Tokx`: X = all the mana the cost leaves; a flashback keeps its own cost), the planner's
    // creature X tutors (`Xtutor`: X = the planner's value, `Player::plan_x`, the mana its X is paid with; none planned: all
    // the spare mana), and a card whose code chooses its own X as the spell is cast (`CardImpl::cast_x`)
    let hook_x =
        g.registry.get(c).and_then(|i| i.cast_x).filter(|_| d.xcount > 0 && !d.tag(Tag::Tokx) && !d.tag(Tag::Xtutor));
    let mut ctx = ctx0;
    if let Some(spec) = crate::impls::common::cast_target_spec(g, c)
        && !crate::impls::common::cast_target_legal(g, p, c, spec, ctx.target)
    {
        // an Aura whose host is a target (Power Artifact) is aimed before anything is paid: one of its own artifacts, or it
        // is not cast
        ctx.target = crate::impls::common::ai_cast_host_before_paying(g, p, c, spec);
        if ctx.target.is_none() {
            return Ok(false);
        }
    }
    if ctx.x == 0 && zone != "gy" && d.xcount > 0 && !crate::human::is_human(g, p) {
        // {X}{X} permanents priced by `cost_of` at the X the AI chooses (`CardImpl::auto_x`, the cost is taken at the same
        // state): the X is recorded with the cast, so they enter with X counters and not with half of everything paid,
        // taxes included
        if let Some(chosen) = crate::cardcode::auto_x(g, p, c) {
            // a cast whose price does not depend on X (Tamiyo's emblem from the hand, Dracogenesis) has X = 0 (107.3b). Not
            // "costs nothing": reducers can bring a real X down to a price of nothing, and its counters are still X
            ctx.x = if crate::engine::mana::x_free(g, p, c) { 0 } else { chosen.unwrap_or(0) };
        }
    }
    // what is taken in life besides the mana: the flashback's and the way's
    let besides = |way: &Option<_>| {
        let way: i32 = way.as_ref().map_or(0, |w: &crate::engine::gycast::GyWay| w.life);
        way + if zone == "gy" { fblife.unwrap_or(0) } else { 0 }
    };
    // the other {X} permanents whose card code chooses no X and whose worth is their X: a creature with no toughness
    // of its own (Mikaeus, the Lunarch), Astral Cornucopia, Wan Shi Tong. All the mana the cost leaves. (Fblthp's
    // cost is entered with its X of 1; Mockingbird's X is chosen by its own option, `t6_copies`)
    let dies_at_0 = d.creature && d.tgh <= 0 || &*d.name == "Astral Cornucopia";
    let plain_x = d.xcount > 0
        && d.perm
        && (dies_at_0 || &*d.name == "Wan Shi Tong, Librarian")
        && !d.tag(Tag::Tokx)
        && !d.tag(Tag::Xtutor)
        && hook_x.is_none()
        && g.registry.get(c).is_none_or(|i| i.auto_x.is_none())
        && ctx.x == 0
        && !crate::human::is_human(g, p);
    if zone != "gy" && (d.tag(Tag::Tokx) || d.tag(Tag::Xtutor) || hook_x.is_some() || plain_x) {
        let per = d.xcount.max(1); // ({X}{X}: two mana for each, Walking Ballista)
        let x = match g.player(p).plan_x.filter(|_| d.tag(Tag::Xtutor)) {
            Some(x) => x as i32, // --- t6-xtutor: paid with the cost
            None => {
                let spare = max_x(g, p, c, per, cv);
                match hook_x {
                    Some(f) => f(g, p, c, spare as u32).min(spare as u32) as i32,
                    None => spare,
                }
            }
        };
        let Some(x) = winnower_x(g, p, c, x, max_x(g, p, c, per, cv)) else { return Ok(false) };
        if x == 0 && hook_x.is_some() && !d.perm {
            return Ok(false); // a spell whose own code chose X = 0 (an instant or sorcery) does nothing: not cast
        }
        // at X = 0 a creature with no toughness of its own dies as it enters, and Astral Cornucopia makes no mana
        if x == 0 && plain_x && dies_at_0 && !crate::engine::mana::x_free(g, p, c) {
            return Ok(false);
        }
        let gx_cost = cost_of_x(g, p, c, per as i32 * x);
        let x_mana = (per as i32 * x).max(0) as u32;
        symbol_life = phyrexian_life(g, p, c, gx_cost.pips());
        if !can_pay_for(g, p, c, &gx_cost, cv)
            || crate::engine::cast::ai_wastes_cast_for(g, p, c, gx_cost.generic(), gx_cost.pips(), x_mana)
            || !crate::engine::mana::pay_spell_with_life(g, p, c, gx_cost.generic(), gx_cost.pips(), cv, symbol_life)?
        {
            return Ok(false);
        }
        ctx.x = x;
        if hook_x.is_none() {
            ctx.mv = Some(mv_for_x_mana(g, c, x_mana)); // the X mana paid
        }
    } else {
        // --- t6-xtutor: the planner pays X = its target's mana value (set only around its cast), not all the spare mana;
        // the X is paid with the cost (here only a flashback cast, so it is in that price's total: CR 601.2f)
        let plan_x = g.player(p).plan_x.filter(|_| d.tag(Tag::Xtutor)).unwrap_or(0);
        if !d.tag(Tag::Tokx) && !d.tag(Tag::Xtutor) && hook_x.is_none() && !winnower_x_ok(g, p, c, ctx.x) {
            return Ok(false);
        }
        if plan_x > 0 && zone == "gy" {
            if let Some((whole, life)) = crate::engine::gycast::flashback_cost(g, p, c, plan_x) {
                (cost, symbol_life) = (whole, life);
            } else {
                cost = crate::engine::cast::price_with(g, p, c, plan_x, "");
                symbol_life = phyrexian_life(g, p, c, cost.pips());
            }
        } else {
            cost = cost.plus(plan_x, "");
        }
        if zone != "gy"
            && !crate::human::is_human(g, p)
            && let Some((whole, mode)) = crate::cardcode::cast_option(g, p, c, &cost)
        {
            cost = whole;
            ctx.mode = mode.or(ctx.mode);
        }
        if zone != "gy" {
            symbol_life = phyrexian_life(g, p, c, cost.pips());
        }
        // X is chosen before anything is paid, and is part of the one total (601.2b, 601.2f)
        let mut x_paid = None;
        if d.tag(Tag::Tokx) || d.tag(Tag::Xtutor) {
            // (a flashback of an X spell, its own cost) X = all the mana the cost leaves
            let per = d.xcount.max(1);
            let x = match g.player(p).plan_x.filter(|_| d.tag(Tag::Xtutor)) {
                Some(x) => x, // --- t6-xtutor: in the cost already
                None => {
                    let mut x = most_x(g, p, c, &cost, per, cv);
                    if !winnower_x_ok(g, p, c, x as i32) {
                        if x == 0 {
                            return Ok(false);
                        }
                        x -= 1;
                    }
                    cost = cost.plus(x * per, "");
                    x
                }
            };
            x_paid = Some((x, x * per));
        }
        if let Some(f) = hook_x {
            let spare = most_x(g, p, c, &cost, d.xcount, cv);
            let x = f(g, p, c, spare).min(spare);
            cost = cost.plus(x * d.xcount, "");
            ctx.x = x as i32;
        }
        let life = symbol_life.saturating_add(besides(&gy_way));
        if !can_pay_for(g, p, c, &cost, cv)
            || !crate::engine::mana::can_pay_spell_with_life(g, p, c, cost.generic(), cost.pips(), cv, life)
            || !crate::engine::mana::pay_spell_with_life(g, p, c, cost.generic(), cost.pips(), cv, life)?
        {
            return Ok(false);
        }
        if let Some((x, paid)) = x_paid {
            ctx.x = x as i32;
            ctx.mv = Some(mv_for_x_mana(g, c, paid)); // the X mana paid
        }
    }
    crate::engine::reserve::set_held(g, p, None); // the mana is paid: the rest of the cost takes what was held back
    let spent = crate::engine::cast::take_mana_record(g, p);
    // (a card with no compiled cost pays those its tags name below, or at `cast_card`)
    if crate::engine::cast::has_compiled_cost(g, c)
        && !crate::engine::cast::additional_cost_ctx(g, p, c, false, &mut ctx)?
    {
        return Ok(false);
    }
    if zone == "gy"
        && let Some(l) = fblife
    {
        lose_life(g, p, l, Some(p), "life", None)?;
    }
    // Phyrexian symbols paid with 2 life each (every zone priced by `cost_of`/`cost_of_x`: hand, command zone, and a
    // graveyard card cast through Yawgmoth's Will; a flashback pays its own printed cost above)
    if symbol_life > 0 {
        lose_life(g, p, symbol_life, Some(p), "life", None)?;
    }
    if let Some(f) = fodder {
        if !g.perm(f).on_bf || g.perm(f).owner != p {
            return Ok(false);
        }
        if !crate::engine::cast::pay_fodder(g, p, crate::engine::cast::Fodder::Perm(f))? {
            return Ok(false);
        }
    }
    if let Some(w) = &gy_way {
        crate::engine::gycast::pay_extra(g, p, w, &discards)?; // --- gycast: after the mana
        crate::engine::gycast::commit(w, &mut ctx);
    }
    crate::engine::cast::put_mana_record(g, spent);
    // paid above: the compiled costs and Diabolic Intent's creature
    ctx.extra_paid = crate::engine::cast::has_compiled_cost(g, c) || fodder.is_some();
    g.cleared = Some(c);
    cast_card(g, p, c, cast_zone, ctx)?; // from the graveyard: exiled after
    Ok(true)
}

/// sacrifice fodder for removal costs: creatures that are tokens or no bomb
fn rem_fodder(g: &Game, p: PlayerId) -> Vec<PermId> {
    let fodder_max = if super::values::on(g, p) { super::values::BOMB } else { f64::MIN_POSITIVE }; // --- phase4-values
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m) && (x.token || x.cd.is_none_or(|cd| super::values::bomb_of(g, p, cd) < fodder_max))
        })
        .collect()
}

/// a removal spell castable for free (Fierce Guardianship-style with your commander out; Snuff Out for 4 life)
/// what a removal spell costs: (cost, life), from `cost_of` (taxes included). For a card with Phyrexian symbols
/// (Dismember) `cost_of` drops a {X/P} pip the mana can't pay, and the life is 2 per dropped pip.
fn rem_cost(g: &Game, p: PlayerId, c: CardId, more: u32) -> Cost {
    crate::engine::cast::price_with(g, p, c, more, "")
}

fn swamp_land(g: &Game, p: PlayerId) -> bool {
    crate::impls::lands::controlled(g, p).any(|l| {
        let d = g.db.get(g.perm(l).card());
        d.has_subtype("swamp") || &*d.name == "Swamp"
    })
}

fn free_removal(g: &Game, p: PlayerId, c: CardId) -> bool {
    let t = &g.db.get(c).tags;
    ((t.has(Tag::Freecmd) && commander_out(g, p)) || (t.has(Tag::Snuff) && g.player(p).life > 12 && swamp_land(g, p)))
        && altcost::tax_payable(g, p, c) // a free cast still pays the cost increases (Defense Grid)
        && !crate::engine::cast::ai_wastes_free_cast(g, p, c)
}

fn rem_spec(g: &Game, c: CardId) -> (&str, &str, bool) {
    let t = &g.db.get(c).tags;
    (t.str(Tag::Rem).unwrap_or(""), t.str(Tag::Tgt).unwrap_or("c"), t.has(Tag::Mv4))
}

/// the cards p may cast as a spell now, with the zone: the hand, and the top card of the library under a Mystic Forge
/// (an artifact or colourless card), which the removal and wipe options and their executors treat like a hand card
fn spell_sources(g: &Game, p: PlayerId) -> Vec<(CardId, &'static str)> {
    let mut v: Vec<(CardId, &'static str)> = g.player(p).hand.iter().map(|&c| (c, "hand")).collect();
    if let Some(t) = crate::impls::karn_engines::forge_top_card(g, p) {
        v.push((t, "lib"));
    }
    // --- gycast: a card in the graveyard p may cast under a permission (`engine::gycast::gyp`: Emet-Selch's trigger, Vohar,
    // Bösium Strip, a flashback mark, Yawgmoth's Will)
    v.extend(g.player(p).gy.iter().filter(|&&c| crate::engine::gycast::gyp(g, p, c).is_some()).map(|&c| (c, "gyp")));
    v
}

/// where c is cast from for removal / wipe code: the hand, or the top of the library under a Mystic Forge, or the graveyard
/// under a permission ("gyp")
fn source_zone(g: &Game, p: PlayerId, c: CardId) -> Option<&'static str> {
    if g.player(p).hand.contains(&c) {
        Some("hand")
    } else if crate::impls::karn_engines::forge_top_card(g, p) == Some(c) {
        Some("lib")
    } else {
        crate::engine::gycast::gyp(g, p, c).map(|_| "gyp")
    }
}

/// the zone name the cast checks and the cast itself use for a spell source: "gyp" is "mgy" under a way (the spell carries
/// what the way says) and "gy" under a mark or Yawgmoth's Will (exiled afterwards)
fn cast_zone_of(g: &Game, p: PlayerId, c: CardId, zone: &'static str) -> &'static str {
    if zone != "gyp" {
        return zone;
    }
    crate::engine::gycast::gyp(g, p, c).map_or("mgy", |gp| crate::engine::gycast::gyp_zone(&gp))
}

/// brain.removal_options
pub fn removal_options(g: &Game, p: PlayerId, s: &Situation) -> Vec<Opt> {
    let mut out = vec![];
    let main = is_main(hand_key(g, p));
    let caution = style(g, g.player(p).key).caution;
    for (c, zone) in spell_sources(g, p) {
        let d = g.db.get(c);
        let t = &d.tags;
        if !t.has(Tag::Rem) || d.creature {
            continue;
        }
        if !crate::engine::cast::extra_payable(g, p, c) {
            continue; // Rite of Oblivion with nothing to sacrifice, Bone Shards with nothing the AI gives
        }
        if g.cast_checks() && !castable(g, p, c, cast_zone_of(g, p, c, zone)) {
            continue; // a lock, or Vexing Bauble / Chalice of the Void: cast_removal would refuse it
        }
        let fods = rem_fodder(g, p);
        let extra = if t.has(Tag::Sacor4) && fods.is_empty() { 4 } else { 0 };
        let cost = rem_cost(g, p, c, extra);
        // an alternative cost (Snapback, Pyrokinesis: cards exiled from hand) when the mana can't be paid
        let free = zone != "gyp" && free_removal(g, p, c);
        let alt = !free && zone == "hand" && altcost::use_alt(g, p, c, None, &cost);
        // Wear // Tear: each way has its own cost, so what is payable depends on the target
        let split = &*d.name == split::WEAR_TEAR;
        if !split && !free && !alt && !can_pay_price(g, p, c, cost.generic(), cost.pips(), t.has(Tag::Convoke)) {
            continue;
        }
        if t.has(Tag::Needart3) && crate::engine::values::artifact_count(g, p) < 3 {
            continue;
        }
        let (rk, tgt, mv4) = rem_spec(g, c);
        let mut tg = legal_targets(g, p, rk, tgt, mv4, Some(c));
        if split {
            let pays = |g: &Game, way: &Cost| can_pay_spell(g, p, c, way, false);
            tg.retain(|&m| split::ai_way(g, p, c, m, &pays).is_some());
        }
        if !main && s.combo_near && crate::impls::t6_plans::is_t6(g, p) {
            // Tier 6: with an opponent close to winning, the answer goes to its pieces
            let on_arch: Vec<PermId> = tg.iter().copied().filter(|&m| Some(g.perm(m).owner) == s.leader).collect();
            if !on_arch.is_empty() {
                tg = on_arch;
            }
        }
        if t.has(Tag::Losemv) {
            // (Feed the Swarm: the life lost is the target's mana value)
            tg.retain(|&m| {
                let mv = g.perm(m).cd.map_or(0, |cd| g.db.get(cd).cmc as i32);
                super::guards::out_of_reach(g, p, mv)
                    || !super::guards::kills_caster(g, p, c, |h| cast_removal(h, p, c, &[m], 0, None))
            });
        }
        let Some(best) = max_by(&tg, |m| super::values::pval_for(g, p, m)) else { continue };
        let mut v = super::values::pval_for(g, p, best);
        if Some(g.perm(best).owner) == s.leader {
            v *= 1.25;
        }
        if !main && crate::impls::t6_plans::is_t6(g, p) {
            if s.combo_near && Some(g.perm(best).owner) == s.leader {
                v += 3.0; // Tier 6: answers are spent on the archenemy's engine
            } else if d.instant && !s.combo_near && v < 4.5 {
                continue; // Tier 6: held for the win attempt, not fired at the first creature
            }
        }
        if s.combo_near && super::values::pval_for(g, p, best) >= 8.0 {
            v += 2.0;
        }
        if !main && v < 2.5 {
            continue; // outside decks: no removal on trivial targets
        }
        let mut u = v - 3.5 - super::guards::harm_cost(g, p, c);
        if zone == "gyp" {
            u -= crate::engine::gycast::EXILED_PEN; // --- gycast: the recast is exiled afterwards, as a flashback is scored
        }
        if alt {
            u -= 1.5 * altcost::lost(g, p, c, None); // cards given up instead of mana
        }
        if d.instant {
            u -= 1.2 * caution * g.settings.instant_extra as f64 / 2.0; // instants are worth holding
        }
        if t.has(Tag::Needsac) && fods.is_empty() {
            continue;
        }
        if let Some(pc) = t.str(Tag::Pactpay)
            && !pact_affordable(g, p, pc)
        {
            continue; // Slaughter Pact: or lose the game
        }
        out.push(Opt {
            utility: u,
            label: format!("{} -> {}", d.name, g.perm(best).name),
            act: Some(Action::Removal { card: c, targets: tg.clone(), kick: 0, kind: None }),
        });
        if let Some(k) = t.int(Tag::Kick)
            && rk.starts_with("dmg")
            && {
                let kicked = rem_cost(g, p, c, k as u32);
                can_pay_price(g, p, c, kicked.generic(), kicked.pips(), false)
            }
        {
            let kd = format!("dmg{}", rk[3..].parse::<i32>().unwrap_or(0) + 2); // Burst Lightning kicked: 4 damage
            let tg4 = legal_targets(g, p, &kd, tgt, mv4, Some(c));
            if let Some(b4) = max_by(&tg4, |m| super::values::pval_for(g, p, m))
                && super::values::pval_for(g, p, b4) > v + 1.0
            {
                out.push(Opt {
                    utility: super::values::pval_for(g, p, b4) - 4.5,
                    label: format!("{} (kicked) -> {}", d.name, g.perm(b4).name),
                    act: Some(Action::Removal { card: c, targets: tg4, kick: k as u32, kind: Some(intern(&kd)) }),
                });
            }
        }
    }
    out
}

/// brain.attack_response: d (the AI) is attacked: with priority in the declare attackers step, kill an attacker with
/// instant removal when it's worth the card (a valuable creature, or the attack is dangerous)
pub fn attack_response(g: &mut Game, d: PlayerId, p: PlayerId, atk: &[PermId]) -> Res<bool> {
    // --- generic-paths: Mishra's Factory and Foundry animate to block a dangerous attack (any deck)
    crate::impls::karn::block_response(g, d, p, atk)?;
    if crate::impls::titania::is_deck(g.player(d).key) && crate::impls::titania::attack_fog(g, d, p, atk)? {
        return Ok(true);
    }
    if crate::impls::t3_marwyn::ambush_response(g, d, p, atk)? {
        return Ok(true); // --- Tier 3 (marwyn): Galadhrim Ambush
    }
    if settle_response(g, d, p, atk)? {
        return Ok(true);
    }
    let gand = has(g, d, Tag::Gandalf); // Gandalf: sorceries at instant speed
    if gand && gandalf_wipe_response(g, d, p, atk)? {
        return Ok(true);
    }
    let rem: Vec<CardId> = g
        .player(d)
        .hand
        .iter()
        .copied()
        .filter(|&c| {
            let x = g.db.get(c);
            (x.instant || (gand && x.sorcery))
                && x.tag(Tag::Rem)
                && !x.creature
                && crate::engine::cast::extra_payable(g, d, c)
                && !(g.cast_checks() && !castable(g, d, c, "hand"))
        })
        .collect();
    // --- generic-paths: the answers d's permanents give (Ballista Squad, Lawbringer, Lightbringer)
    let answers = crate::impls::galadriel::attack_answers(g, d, p, atk);
    if (rem.is_empty() && answers.is_empty()) || atk.is_empty() {
        return Ok(false);
    }
    let incoming: i32 = atk
        .iter()
        .filter(|&&m| g.perm(m).on_bf && g.perm(m).owner == p)
        .map(|&m| epow(g, m) * if double_strike(g, m) { 2 } else { 1 })
        .sum();
    let dl = g.player(d).life;
    let mine: Vec<PermId> = atk.iter().copied().filter(|&m| g.perm(m).on_bf && g.perm(m).owner == p).collect();
    let danger = incoming as f64 >= dl as f64 * 0.5
        || crate::engine::combat::poison_share(g, d, &mine) >= 0.5 // --- c3: infect and toxic: ten counters kill
        || atk.iter().any(|&m| g.perm(m).is_cmd && crate::engine::values::cmd_dmg_by(g, d, p, m) + epow(g, m) >= 21);
    let mut best: Option<(f64, CardId, PermId)> = None;
    for &c in &rem {
        let x = g.db.get(c);
        let cost = rem_cost(g, d, c, 0);
        let alt = altcost::use_alt(g, d, c, None, &cost);
        if !alt && !can_pay_price(g, d, c, cost.generic(), cost.pips(), x.tag(Tag::Convoke)) {
            continue;
        }
        if x.tag(Tag::Needsac) || x.tag(Tag::Pactpay) {
            continue;
        }
        let (rk, tgt, mv4) = rem_spec(g, c);
        for m in legal_targets(g, d, rk, tgt, mv4, Some(c)) {
            if !atk.contains(&m) {
                continue;
            }
            let pen = if alt { 1.5 * altcost::lost(g, d, c, None) } else { 0.0 };
            let v = pval(g, m) + if danger { 3.0 } else { 0.0 } + 0.3 * epow(g, m) as f64 - pen;
            if best.is_none_or(|b| v > b.0) {
                best = Some((v, c, m));
            }
        }
    }
    // --- generic-paths: a permanent's answer, when it is worth it and about as good as the best removal spell
    if let Some(&(v2, a)) = answers.iter().fold(None, |b: Option<&(f64, _)>, x| match b {
        Some(y) if y.0 >= x.0 => Some(y),
        _ => Some(x),
    }) && v2 + if danger { 3.0 } else { 0.0 } - 3.0 > 0.0
        && best.is_none_or(|b| v2 >= b.0 - 1.0)
        && crate::impls::galadriel::answer(g, d, a)?
    {
        g.player_mut(d).stat("attack_removal", 1);
        return Ok(true);
    }
    let Some((v, c, m)) = best else { return Ok(false) };
    let caution = style(g, g.player(d).key).caution;
    if v - 3.5 - 1.2 * caution * g.settings.instant_extra as f64 / 2.0 <= 0.0 {
        return Ok(false);
    }
    crate::glog!(g, "  {} answers the attack: {} -> {}", g.player(d).name, g.db.get(c).name, g.perm(m).name);
    if !cast_removal(g, d, c, &[m], 0, None)? {
        return Ok(false);
    }
    g.player_mut(d).stat("attack_removal", 1);
    Ok(true)
}

/// the largest X for which `cost_of_x` of the spell is payable with p's mana (0 when only X = 0, or nothing, is): `per` is
/// the number of {X} in the cost ({X}{X} is 2), so the generic part is `per * X`. A generic reducer (Jet Medallion) takes
/// its {1} off that generic part, so X runs past the spare mana by what it takes off (all of X, if it is a big enough pile);
/// taxes come after it and floors apply as in `cost_of`. The cost never decreases as X grows and a payable X stays payable
/// for every smaller X, so this is a binary search of X in 0..=(spare * per + 64): 64 is far more than any pile of generic
/// reducers takes off. K'rrik's pips are dropped by `cost_of_x` itself, where the life allows
pub fn max_x(g: &Game, p: PlayerId, c: CardId, per: u32, cv: bool) -> i32 {
    max_x_upto(g, p, c, per, cv, i32::MAX)
}

/// `max_x` for a caller that wants no X above `cap` (Chalice of the Void names 1 to 3, Hangarback Walker 1 to 4): the
/// binary search runs over 0..=cap, a handful of prices instead of seven. The test for a price that does not depend on X
/// is `engine::mana::x_free`, the same probe `cost_of` uses, so the two cannot disagree: a pile of reducers that brings a
/// small X down to nothing is not mistaken for it
pub fn max_x_upto(g: &Game, p: PlayerId, c: CardId, per: u32, cv: bool, cap: i32) -> i32 {
    let per = per.max(1) as i32;
    let total = total_mana_spell(g, p, c, cv) as i64;
    // (a person's mana is the pool, which `total_mana_spell` does not count: no reducer margin for a seat the AI only
    // estimates for, so the practice-mode hook options keep what they showed)
    let margin = if crate::human::is_human(g, p) { 0 } else { 64 };
    let top = (total * per as i64 + margin).min((i32::MAX / per) as i64) as i32;
    let payable = |x: i32| {
        let (gn, pips) = cost_of_x(g, p, c, per * x).parts();
        can_pay_price(g, p, c, gn, &pips, cv)
    };
    let (mut lo, mut hi) = (0, top.min(cap.max(0))); // lo is payable or 0; the answer is in lo..=hi
    while lo < hi {
        let mid = lo + (hi - lo + 1) / 2;
        if payable(mid) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    // (Void Winnower: X counts in the spell's mana value, so only an X of one parity can be cast)
    if lo > 0 && g.db.get(c).xcount == per as u32 && !winnower_x_ok(g, p, c, lo) {
        lo -= 1;
    }
    // a cast that costs the same whatever X is (Tamiyo's emblem from the hand, Dracogenesis: no mana cost) has X = 0 (107.3b)
    if lo > 0 && crate::engine::mana::x_free(g, p, c) {
        return 0;
    }
    lo
}

/// `per * x` as the X the cost is priced at, or None when it does not fit (no pool pays such a cost)
fn x_total(x: i32, per: u32) -> Option<i32> {
    i32::try_from(per.max(1) as i64 * x.max(0) as i64).ok()
}

/// can p pay `cost_of_x` of the spell at X = x (`per` as in `max_x`); false for an X too large to price
pub fn can_pay_x(g: &Game, p: PlayerId, c: CardId, x: i32, per: u32, cv: bool) -> bool {
    let Some(xt) = x_total(x, per) else { return false };
    let (gn, pips) = cost_of_x(g, p, c, xt).parts();
    can_pay_price(g, p, c, gn, &pips, cv)
}

/// pay `cost_of_x` of the spell at X = x (`per` as in `max_x`) in one payment, and charge the life its unpaid Phyrexian and
/// K'rrik pips cost (2 each, as `do_cast_with` does). False, nothing paid, if the mana can't (or X is too large to price)
pub fn pay_x(g: &mut Game, p: PlayerId, c: CardId, x: i32, per: u32, cv: bool) -> Res<bool> {
    let Some(xt) = x_total(x, per) else { return Ok(false) };
    let cost = cost_of_x(g, p, c, xt);
    let life = if crate::human::is_human(g, p) {
        // a person's price keeps every symbol, and they choose the life (Garth One-Eye's Terror under K'rrik)
        use crate::human::{legal, mana};
        let mut gn = cost.generic();
        let (_, mut pips) = legal::quoted(g, p, c, |g| cost_of_x(g, p, c, xt).parts());
        legal::unwritten_symbols(g, p, c, &mut pips);
        let ways = legal::payment_ways(g, p, c, gn, &pips, 0);
        if ways.is_empty() {
            return Ok(false);
        }
        let phy = legal::life_symbols(g, p, c, &pips);
        let name = g.db.get(c).name.to_string();
        let Some(k) = mana::ask_way(g, p, &name, &phy, &pips, &ways)? else { return Ok(false) };
        gn = crate::engine::mana::symbol_generic(g, p, c, gn, &pips, &ways[k].1);
        pips = ways[k].1.clone();
        if !crate::engine::mana::pay_spell_with_life(g, p, c, gn, &pips, cv, 0)? {
            return Ok(false);
        }
        ways[k].0
    } else {
        let life = phyrexian_life(g, p, c, cost.pips());
        if !crate::engine::mana::can_pay_spell_with_life(g, p, c, cost.generic(), cost.pips(), cv, life)
            || crate::engine::cast::ai_wastes_cast_for(g, p, c, cost.generic(), cost.pips(), xt.max(0) as u32)
            || !crate::engine::mana::pay_spell_with_life(g, p, c, cost.generic(), cost.pips(), cv, life)?
        {
            return Ok(false);
        }
        life
    };
    if life > 0 {
        lose_life(g, p, life, Some(p), "life", None)?;
    }
    Ok(true)
}

/// can_pay with spell c being paid for (Karn's mana is not for nonartifact spells: `Game::pay_for`)
fn can_pay_for(g: &mut Game, p: PlayerId, c: CardId, cost: &Cost, cv: bool) -> bool {
    let prev = g.pay_for.replace(c);
    let ok = crate::engine::mana::can_pay_price(g, p, c, cost.generic(), cost.pips(), cv);
    g.pay_for = prev;
    ok
}

/// the mana and the symbol life of a quoted price (`mana::pay_price`)
fn pay_for(g: &mut Game, p: PlayerId, c: CardId, cost: &Cost, cv: bool) -> Res<bool> {
    crate::engine::mana::pay_price(g, p, c, cost.generic(), cost.pips(), cv)
}

/// How far below the best value on the table a nonland permanent, and a nonbasic land, may be and still be drawn.
const NEAR_BEST: f64 = 1.5;
const NEAR_BEST_LAND: f64 = 0.5;

/// What removal is aimed at among the legal targets `live`, each with its weight. A basic land never while a nonland
/// permanent is legal; a nonbasic land only when it is worth about as much as the best target (Gaea's Cradle, Cabal
/// Coffers).
fn near_best(g: &Game, p: PlayerId, live: Vec<PermId>) -> Vec<(f64, PermId)> {
    let land = |m: PermId| !g.is_creature(m) && crate::engine::values::ptypes(g, m).has(crate::cards::Types::LAND);
    let basic = |m: PermId| land(m) && g.perm(m).cd.is_some_and(|c| g.db.get(c).basic);
    let spells = live.iter().any(|&m| !land(m));
    let worth: Vec<(f64, PermId)> = live
        .into_iter()
        .filter(|&m| !spells || !basic(m))
        .map(|m| {
            let v = super::values::pval_for(g, p, m);
            // what a land that taps for several is worth beyond a land drop
            // (only a card can be asked: a token has none)
            let mana =
                g.perm(m).cd.filter(|_| land(m)).and_then(|_| crate::cardcode::dyn_mana_land(g, g.perm(m).owner, m));
            (mana.map_or(v, |n| v.max(f64::from(n) - 1.0)), m)
        })
        .collect();
    let best = worth.iter().map(|w| w.0).fold(f64::NEG_INFINITY, f64::max);
    worth
        .into_iter()
        .filter(|&(v, m)| !land(m) || v >= best - if spells { NEAR_BEST_LAND } else { NEAR_BEST })
        .map(|(v, m)| (v / 1.5, m))
        .collect()
}
/// brain.cast_removal: p casts removal spell c at one of tg (sampled by value), kicked for `kick` more
pub fn cast_removal(g: &mut Game, p: PlayerId, c: CardId, tg: &[PermId], kick: u32, kind: Option<Sym>) -> Res<bool> {
    let db = g.db.clone();
    let d = db.get(c);
    if super::guards::kills_caster(g, p, c, |h| cast_removal(h, p, c, tg, kick, kind)) {
        return Ok(false);
    }
    let cv = d.tag(Tag::Convoke);
    let fods = rem_fodder(g, p);
    let extra = kick + if d.tag(Tag::Sacor4) && fods.is_empty() { 4 } else { 0 };
    let Some(zone) = source_zone(g, p, c) else { return Ok(false) };
    let free = zone != "gyp" && free_removal(g, p, c);
    if !crate::engine::cast::extra_payable(g, p, c) {
        return Ok(false);
    }
    let mut cost = rem_cost(g, p, c, extra); // (the whole price: `cast::price_with`)
    // --- gycast: from the graveyard under a permission: the way's extra cost is planned now and paid after the mana
    let gp = if zone == "gyp" { crate::engine::gycast::gyp(g, p, c) } else { None };
    if zone == "gyp" && gp.is_none() {
        return Ok(false);
    }
    let gy_way = match &gp {
        Some(crate::engine::gycast::Gyp::Way(w)) => Some(w.clone()),
        _ => None,
    };
    let discards = match &gy_way {
        Some(w) => match crate::engine::gycast::extra_ok(g, p, w) {
            Some(d) => d,
            None => return Ok(false),
        },
        None => vec![],
    };
    let cz = cast_zone_of(g, p, c, zone);
    let alt = !free && kick == 0 && zone == "hand" && altcost::use_alt(g, p, c, None, &cost);
    let split = &*d.name == split::WEAR_TEAR;
    if !split && !free && !alt && !can_pay_for(g, p, c, &cost, cv) {
        return Ok(false);
    }
    if g.cast_checks() && !castable(g, p, c, cz) {
        return Ok(false);
    }
    let live: Vec<PermId> = tg
        .iter()
        .copied()
        .filter(|&m| g.perm(m).on_bf && !untargetable(g, m))
        .filter(|&m| !split || split::ai_way(g, p, c, m, &|g, way| can_pay_spell(g, p, c, way, false)).is_some())
        .filter(|&m| !free || crate::engine::removal::x_allows(g, c, 0, m)) // (cast free: X = 0)
        .collect();
    let live = near_best(g, p, live);
    if live.is_empty() {
        return Ok(false);
    }
    let t = temp(g, p);
    let target = sample(&mut g.rng, &live, t).unwrap();
    // which half, or both fused: its cost, mana value and second target
    let mut halves = Ctx::default();
    if split {
        let pays = |g: &Game, way: &Cost| can_pay_spell(g, p, c, way, false);
        let Some(way) = split::ai_prepare(g, p, c, target, &mut halves, &pays) else { return Ok(false) };
        if !free {
            cost = way;
        }
    }
    // the half this target makes it (Wear // Tear) is what a lock judges, before anything is paid
    let spell = crate::impls::faces::cast_as(g, c, &Ctx { target: Some(target), ..halves.clone() });
    if spell != c && g.cast_checks() && crate::engine::cast::forbidden(g, p, c, spell, cz) {
        return Ok(false);
    }
    // what this target adds (the {X} of Disembowel and the like, Bloodchief's Thirst's kicker): the whole price again, with
    // it in the total before reductions and Trinisphere (CR 601.2f)
    let mut x = 0;
    if let Some((more, syms)) = crate::engine::removal::target_add(g, p, c, target).filter(|_| !free) {
        cost = crate::engine::cast::price_with(g, p, c, extra + more, &syms);
        if !can_pay_for(g, p, c, &cost, cv) {
            return Ok(false);
        }
        if crate::engine::removal::x_extra(g, p, c, target).is_some() {
            x = g.perm(target).cd.map_or(0, |t| g.db.get(t).cmc as i32);
        }
    }
    let mut fod = None;
    if d.tag(Tag::Needsac) || (d.tag(Tag::Sacor4) && !fods.is_empty()) {
        if fods.is_empty() {
            return Ok(false);
        }
        fod = min_by(&fods, |x| sac_worth(g, x));
    }
    // what the other costs take is not what pays: the creature sacrificed (unless its mana can be made first) and the
    // cards discarded
    let mut held = Held::default();
    if let Some(f) = fod
        && !alt
        && !free
    {
        let Some(h) = reserve::hold_for(g, p, c, &cost, cv, |g| Ok(g.perm(f).on_bf))? else { return Ok(false) };
        held = h;
    }
    held.cards.extend(&discards);
    let paid = reserve::holding(g, p, held, |g| -> Res<bool> {
        Ok(if alt {
            altcost::pay_alt(g, p, c, None)?.ok()
        } else if free {
            crate::engine::cast::pay_free(g, p, c, cz)?.ok() // free: only the cost increases are paid
        } else {
            can_pay_for(g, p, c, &cost, cv) && pay_for(g, p, c, &cost, cv)?
        })
    })?;
    if !paid {
        return Ok(false);
    }
    if !alt && free && d.tag(Tag::Snuff) && !(d.tag(Tag::Freecmd) && commander_out(g, p)) {
        lose_life(g, p, 4, Some(p), "life", None)?;
    }
    let spent = crate::engine::cast::take_mana_record(g, p);
    if let Some(f) = fod {
        die(g, f, "sac")?;
    }
    if zone == "lib" {
        g.player_mut(p).library.pop(); // Mystic Forge: cast from the top
    }
    let mut ctx = match split {
        true => Ctx { rem_kind: kind, ..halves },
        false => Ctx { target: Some(target), rem_kind: kind, x, ..Ctx::default() },
    };
    // Lash of the Balrog's creature or {4} is paid here; any other additional cost at `cast_card`
    ctx.extra_paid = d.tag(Tag::Sacor4) || fod.is_some();
    if let Some(w) = &gy_way {
        crate::engine::gycast::pay_extra(g, p, w, &discards)?; // --- gycast: after the mana
        crate::engine::gycast::commit(w, &mut ctx);
    }
    crate::engine::cast::put_mana_record(g, spent);
    g.cleared = Some(c);
    // (a countered spell was cast: only one that was not goes back)
    if !crate::engine::cast::cast_outcome(g, p, c, cz, ctx)?.was_cast() {
        if zone == "lib" {
            g.player_mut(p).exile.take(c);
            g.player_mut(p).library.push(c);
        }
        return Ok(false);
    }
    g.player_mut(p).stat("removal_cast", 1);
    Ok(true)
}

/// brain.wipe_options. eot: the end of the turn before yours, where only instant-speed wipes (Cyclonic Rift's
/// overload) are offered; in the main phase an instant-speed wipe is held for that window unless the danger is now.
pub fn wipe_options(g: &Game, p: PlayerId, s: &Situation, eot: bool) -> Vec<Opt> {
    let mut out = vec![];
    for (c, zone) in spell_sources(g, p) {
        let d = g.db.get(c);
        let Some(kind) = d.tags.str(Tag::Wipe) else { continue };
        if eot
            && !d.instant
            && !(d.sorcery && (has(g, p, Tag::Gandalf) || crate::impls::karn_cards::liberator_flash(g, p, c)))
        // (Liberator: All Is Dust)
        {
            continue;
        }
        if zone == "gyp" && overload_barred(g, p, c, kind) {
            continue; // flashback and overload are both alternative costs: a marked card is not overloaded (CR 118.9a)
        }
        let cost = decks::wipe_cost(g, p, c);
        let (cg, cp) = (cost.generic(), cost.pips().to_string());
        let alt = zone == "hand" && altcost::use_alt(g, p, c, None, &cost); // Sunscour: two white cards instead of {5}{W}{W}
        if (!alt && !can_pay_price(g, p, c, cg, &cp, false))
            || (g.cast_checks() && !castable(g, p, c, cast_zone_of(g, p, c, zone)))
        {
            continue;
        }
        let (ol, ml, victim) = decks::wipe_eval(g, p, kind);
        if ol <= 0.0 {
            continue; // hits nothing of theirs (Nibelheim Aflame with no creature of ours)
        }
        // --- ai-table-fixes (AI_WIPEVALUE): a wipe that costs the caster as much as the table is held unless it is
        // about to lose
        if super::table_fixes::wipevalue_on() && !matches!(kind, "rift" | "rebuke" | "vandal") {
            let theirs: Vec<f64> =
                g.opps(p).filter(|&q| g.player(q).alive).map(|q| decks::wipe_loss(g, q, kind, p)).collect();
            if super::table_fixes::wipe_blocked(decks::wipe_loss(g, p, kind, p), &theirs, s.danger) {
                continue;
            }
        }
        let mut u = (ol - 1.2 * ml) / 2.2 - 2.5 + 2.0 * s.danger.min(1.5);
        if g.player(p).key == "sephfs" {
            match crate::impls::sephfs::wipe_utility(g, p, c, kind, s.danger) {
                Some(v) => u = v,
                None => continue,
            }
        }
        if zone == "gyp" {
            u -= crate::engine::gycast::EXILED_PEN; // --- gycast: the recast is exiled afterwards, as a flashback is scored
        }
        if alt {
            u -= 1.5 * altcost::lost(g, p, c, None); // cards given up instead of mana
        }
        if d.instant && !eot && s.danger < 0.8 {
            u -= 1.5; // held: at the end of the turn before yours it sticks
        }
        out.push(Opt { utility: u, label: d.name.to_string(), act: Some(Action::Wipe { card: c, victim }) });
    }
    out
}

/// a card in the graveyard cast with a flashback mark (Snapcaster Mage, Dralnu) pays the flashback cost, so the overloaded
/// form of Cyclonic Rift and Vandalblast ({6}{U}, {4}{R}: `decks::wipe_cost`) is not open to it. A way that pays the mana cost
/// (Emet-Selch, Vohar, Bösium Strip) and Yawgmoth's Will may overload
fn overload_barred(g: &Game, p: PlayerId, c: CardId, kind: &str) -> bool {
    matches!(kind, "rift" | "vandal")
        && matches!(crate::engine::gycast::gyp(g, p, c), Some(crate::engine::gycast::Gyp::Mark))
}

/// the executor of a wipe option
pub fn cast_wipe(g: &mut Game, p: PlayerId, c: CardId, victim: Option<PlayerId>) -> Res<bool> {
    if super::guards::kills_caster(g, p, c, |h| cast_wipe(h, p, c, victim)) {
        return Ok(false);
    }
    let cost = decks::wipe_cost(g, p, c);
    let Some(zone) = source_zone(g, p, c) else { return Ok(false) };
    if zone == "gyp" && g.db.get(c).tags.str(Tag::Wipe).is_some_and(|k| overload_barred(g, p, c, k)) {
        return Ok(false);
    }
    // --- gycast: from the graveyard under a permission: the way's extra cost is planned now and paid after the mana
    let gp = if zone == "gyp" { crate::engine::gycast::gyp(g, p, c) } else { None };
    if zone == "gyp" && gp.is_none() {
        return Ok(false);
    }
    let gy_way = match gp {
        Some(crate::engine::gycast::Gyp::Way(w)) => Some(w),
        _ => None,
    };
    let discards = match &gy_way {
        Some(w) => match crate::engine::gycast::extra_ok(g, p, w) {
            Some(d) => d,
            None => return Ok(false),
        },
        None => vec![],
    };
    let cz = cast_zone_of(g, p, c, zone);
    let alt = zone == "hand" && altcost::use_alt(g, p, c, None, &cost);
    if g.cast_checks() && !castable(g, p, c, cz) {
        return Ok(false);
    }
    // a card to be discarded is not exiled for mana first
    let held = Held { cards: discards.clone(), ..Held::default() };
    let paid = reserve::holding(g, p, held, |g| -> Res<bool> {
        Ok(if alt {
            altcost::pay_alt(g, p, c, None)?.ok()
        } else {
            can_pay_for(g, p, c, &cost, false) && pay_for(g, p, c, &cost, false)?
        })
    })?;
    if !paid {
        return Ok(false);
    }
    let spent = crate::engine::cast::take_mana_record(g, p);
    if zone == "lib" {
        g.player_mut(p).library.pop(); // Mystic Forge: cast from the top
    }
    let mut ctx = Ctx { victim, ..Ctx::default() };
    if let Some(w) = &gy_way {
        crate::engine::gycast::pay_extra(g, p, w, &discards)?; // --- gycast: after the mana
        crate::engine::gycast::commit(w, &mut ctx);
    }
    crate::engine::cast::put_mana_record(g, spent);
    g.cleared = Some(c);
    // (a countered spell was cast: only one that was not goes back)
    if !crate::engine::cast::cast_outcome(g, p, c, cz, ctx)?.was_cast() {
        if zone == "lib" {
            g.player_mut(p).exile.take(c);
            g.player_mut(p).library.push(c);
        }
        return Ok(false);
    }
    g.player_mut(p).stat("wipes_cast", 1);
    Ok(true)
}

// ------------------------------------------------------------------ deck-specific plays
/// brain.special_options: the plays your decks' own plans add. Only legal plays are listed, so the distribution is
/// over real choices.
pub fn special_options(g: &mut Game, p: PlayerId, _s: &Situation, post: bool) -> Res<Vec<Opt>> {
    match hand_key(g, p) {
        "omnath" => crate::impls::titania::titania_special(g, p, post),
        "kraum" => crate::impls::tymna_cards::kraum_special(g, p, post),
        "sephfs" => crate::impls::sephfs::options(g, p, post),
        _ => Ok(vec![]),
    }
}

/// brain.extra_options: Disruptor Flute, flashback, Crackle with Power, burn to the face, Clues
pub fn extra_options(g: &mut Game, p: PlayerId, s: &Situation, post: bool, sorcery_ok: bool) -> Vec<Opt> {
    let mut o = vec![];
    // Disruptor Flute (flash): worth casting when there's a name that really hurts an opponent
    for &c in &g.player(p).hand {
        if !g.db.get(c).tag(Tag::Flute) {
            continue;
        }
        let (cg, cp) = cost_of(g, p, c).parts();
        if !can_pay_price(g, p, c, cg, &cp, false) {
            continue;
        }
        if let Some((name, score)) = decks::flute_pick(g, p)
            && score >= 3.0
        {
            o.push(Opt {
                utility: score * 0.8 - 1.0,
                label: format!("Disruptor Flute (naming {})", g.db.get(name).name),
                act: Some(Action::Cast { card: c, zone: None }),
            });
        }
        break;
    }
    // flashback from the graveyard
    for c in g.player(p).gy.clone() {
        let d = g.db.get(c);
        if d.tags.str(Tag::Fb).is_none() || (d.sorcery && !sorcery_ok) || crate::impls::vivi_cards::ai_own_options(g, c)
        {
            continue;
        }
        // the printed cost, or the card's mana cost when Snapcaster Mage made that cheaper; every tax and reduction in it
        let Some((cg, cp)) = crate::engine::gycast::flashback_price(g, p, c).map(|c| c.parts()) else { continue };
        if !can_pay_price(g, p, c, cg, &cp, false) {
            continue;
        }
        let mut u = card_utility(g, p, s, c);
        if d.tag(Tag::Fbnib) {
            let (ol, ml, _) = decks::wipe_eval(g, p, "nib");
            u = Some((ol - 1.2 * ml) / 2.2 - 1.0 + 1.5);
        }
        let Some(u) = u else { continue };
        o.push(Opt {
            utility: u - 0.5,
            label: format!("{} (flashback)", d.name),
            act: Some(Action::Cast { card: c, zone: Some("gy") }),
        });
    }
    // flashback until end of turn (Snapcaster Mage), at the card's mana cost
    o.extend(crate::impls::snapcaster::granted_options(g, p, s, sorcery_ok));
    // Crackle with Power ({X}{X}{X}{R}{R}): the most X its cost allows
    for &c in &g.player(p).hand {
        if !g.db.get(c).tag(Tag::Crackle)
            || !(sorcery_ok || has(g, p, Tag::Gandalf))
            || (g.cast_checks() && !castable(g, p, c, "hand"))
        {
            continue;
        }
        let x = max_x(g, p, c, 3, false);
        if x < 1 {
            continue;
        }
        let lethal = s.opps.iter().filter(|&&q| crate::engine::life::damage_kills(g, Some(p), None, q, 5 * x)).count();
        o.push(Opt {
            utility: 2.0 + 3.0 * lethal as f64 + x as f64,
            label: format!("Crackle with Power X={x}"),
            act: Some(Action::Crackle { card: c, x: x as u32 }),
        });
    }
    // burn to the face when it kills
    let thor = has(g, p, Tag::Thor) as i32;
    for &c in &g.player(p).hand {
        let d = g.db.get(c);
        let r = crate::engine::removal::rem_now(g, p, c).unwrap_or("");
        if !d.tag(Tag::Face)
            || !r.starts_with("dmg")
            || !can_pay_now(g, p, c)
            || (g.cast_checks() && !castable(g, p, c, "hand"))
        {
            continue;
        }
        let dmg = r[3..].parse::<i32>().unwrap_or(0) + thor;
        let kick = match d.tags.int(Tag::Kick) {
            Some(k)
                if {
                    let cost = crate::engine::cast::price_with(g, p, c, k as u32, "");
                    can_pay_price(g, p, c, cost.generic(), cost.pips(), false)
                } =>
            {
                k as u32
            }
            _ => 0,
        };
        // --- aragorn: with Aragorn out a red burn spell also triggers his 3 damage (to the lowest-life opponent) and
        // Fiery Emancipation triples both; the burn is worth casting at the face then, lethal or not
        let aragorn = crate::impls::aragorn::aragorn_out(g, p);
        let live: Vec<PlayerId> = s.opps.iter().copied().filter(|&q| g.player(q).life > 0).collect();
        let low_q = crate::engine::life::lowest_face(g, &live);
        for &q in &s.opps {
            if !crate::engine::values::may_target_player(g, p, q, d.colors) {
                continue;
            }
            // (with what q gains as it is cast: Kambal)
            let life = g.player(q).life.saturating_add(super::lethal::cast_gain(g, q, p, c));
            let total = if aragorn {
                let extra = if Some(q) == low_q { crate::impls::aragorn::red_damage(g, p, c) } else { 0 };
                dmg.saturating_mul(crate::engine::combat::fiery(g, p)).saturating_add(extra)
            } else {
                dmg
            };
            if aragorn && life > total && Some(q) == low_q {
                o.push(Opt {
                    utility: (0.3 * total as f64).min(6.0),
                    label: format!("{} to the face ({})", d.name, g.player(q).name),
                    act: Some(Action::Face { card: c, q, kick: 0 }),
                });
                continue;
            }
            let dmg = total;
            if crate::engine::life::damage_kills(g, Some(p), None, q, dmg) {
                o.push(Opt {
                    utility: 9.0,
                    label: format!("{} to the face ({})", d.name, g.player(q).name),
                    act: Some(Action::Face { card: c, q, kick: 0 }),
                });
            } else if kick > 0 && crate::engine::life::damage_kills(g, Some(p), None, q, dmg + 2) {
                o.push(Opt {
                    utility: 9.0,
                    label: format!("{} kicked to the face ({})", d.name, g.player(q).name),
                    act: Some(Action::Face { card: c, q, kick }),
                });
            }
        }
    }
    // Clues
    // --- Tiers 4/5 (urza-yawgmoth): Forensic Gadgeteer makes it {1}
    if g.player(p).clues > 0 && can_pay(g, p, crate::impls::t45_urza_yawgmoth::clue_cost(g, p), "", false) {
        o.push(Opt { utility: if post { 2.5 } else { 1.5 }, label: "crack a Clue".into(), act: Some(Action::Clue) });
    }
    o
}

// ------------------------------------------------------------------ main phase
/// brain.hook_options: activated abilities of card code (battlefield, graveyard and hand), the outside decks' generic
/// plays, land abilities and modeled combos. post None: the end-of-turn window.
pub fn hook_options(g: &mut Game, p: PlayerId, s: &Situation, post: Option<bool>) -> Res<Vec<Opt>> {
    let mut o = vec![];
    if !g.hooks.is_empty() {
        for (src, imp) in crate::engine::hooks::hooked(g, Event::Options) {
            // (Lurrus's and Noctis's permissions are static abilities: casting is not activating, so no activation lock applies)
            if g.perm(src).owner == p
                && (!crate::cardcode::ability_locked(g, src, p) || crate::engine::gycast::static_source(g, src))
            {
                // (its activated abilities: restricted mana reads whose)
                o.extend(crate::engine::mana::for_ability(g, src, |g| (imp.options.unwrap())(g, src, p, post))?);
            }
        }
    }
    for c in g.player(p).gy.clone() {
        if let Some(f) = g.registry.get(c).and_then(|i| i.gy_options) {
            let mut plays = f(g, c, p, post)?;
            unlocked(g, p, c, "gy", &mut plays);
            o.extend(plays);
        }
    }
    o.extend(crate::impls::t12_windgrace::emblem_retrace_options(g, p, post)?); // --- urdragon: Wrenn and Six's emblem
    o.extend(crate::impls::bulk_white::face_up_options(g, p, post)?); // face-down creatures turned face up
    o.extend(crate::impls::generic_paths::exile_options(g, p, post)?); // --- generic-paths: a warped Voidborn
    for c in g.player(p).hand.clone() {
        if let Some(f) = g.registry.get(c).and_then(|i| i.hand_options) {
            let mut plays = f(g, c, p, post)?;
            unlocked(g, p, c, "hand", &mut plays);
            o.extend(plays);
        }
    }
    o.extend(crate::impls::t6_legends1::derevi_options(g, p));
    // Omnath also uses the outside decks' generic plays (equip, Dispute, reanimation)
    if !is_main(hand_key(g, p)) || hand_key(g, p) == "omnath" {
        o.extend(pool::special_options(g, p, s, post)?);
    } else if g.player(p).perms.iter().any(|&m| {
        let x = g.perm(m);
        !x.phased && x.cd.is_some_and(|c| &*g.db.get(c).name == "Grave Pact")
    }) || !crate::cardcode::outlets_of(g, p).is_empty()
    {
        o.extend(crate::cardcode::aristocrat_options(g, p, post)?); // Grave Pact: sacrifice for edicts
    }
    o.extend(crate::cardcode::land_options(g, p, post)?);
    o.extend(crate::cardcode::combo_options(g, p, s.ctr_risk, post)?);
    Ok(o)
}

/// Drop the plays of card c that a lock forbids. A spell cast by the card's own code is barred as any other (Teferi,
/// Silence), and so is a suspend; Pithing Needle stops its activated abilities; a foretell, a plot and a land drop are
/// neither
fn unlocked(g: &Game, p: PlayerId, c: CardId, zone: &str, plays: &mut Vec<Opt>) {
    // (Fertile Footsteps is the adventure's option and asks the locks about that face: judged as the creature card, a
    // Chalice of the Void on 7 would hold back a spell with mana value 3)
    if plays.is_empty() || &*g.db.get(c).name == "Beanstalk Giant // Fertile Footsteps" {
        return;
    }
    // (an ability is always asked, for Pithing Needle; a cast only when something may forbid one)
    let casts_locked = g.cast_checks() || crate::engine::values::silenced(g, p);
    plays.retain(|x| {
        let how = crate::human::alt::use_of(x);
        how.is_none() && !casts_locked || crate::engine::cast::use_allowed(g, p, c, zone, how)
    });
}

/// Gandalf, Friend of the Shire: flexible sorceries (card draw, tutors, token makers, targeted removal) with no
/// main-phase reason to be cast now wait for the end-of-turn window (`end_of_turn_window`), which casts sorceries at
/// instant speed, and the mana stays open for instants and flash meanwhile. Not held: ramp, creatures, wipes,
/// protection, removal when the board is dangerous, and draw or tutors while a land drop is still needed.
pub fn gandalf_hold(g: &Game, p: PlayerId, s: &Situation, opts: &mut [Opt]) {
    if !has(g, p, Tag::Gandalf) {
        return;
    }
    for o in opts.iter_mut() {
        let (Some(Action::Cast { card, .. }) | Some(Action::Removal { card, .. })) = &o.act else { continue };
        let d = g.db.get(*card);
        let t = &d.tags;
        if !d.sorcery || d.creature || d.land || t.has(Tag::Wipe) || t.has(Tag::Prot) {
            continue;
        }
        let rem = t.has(Tag::Rem);
        let flex =
            rem || t.has(Tag::Draw) || t.has(Tag::Tokx) || t.has(Tag::Tut) || t.has(Tag::Xtutor) || t.has(Tag::Top);
        if !flex || t.has(Tag::Rock) || t.has(Tag::Dork) || t.has(Tag::Lr) || special(g, *card) {
            continue;
        }
        let needs_land = s.lands_in_hand == 0 && s.turn <= 5;
        if (rem && s.danger >= 0.8) || (!rem && needs_land) {
            continue;
        }
        o.utility -= 3.0;
    }
}

/// --- gycast: the generic cast of graveyard card c under a way (`gycast::gyp`): a spell that is not removal, a wipe, a counter or
/// a special card (those have options of their own that read the same permission). Scored `card_utility` less the 0.5 of an
/// exiled recast
fn gyp_generic(g: &mut Game, p: PlayerId, s: &Situation, c: CardId) -> Res<Option<Opt>> {
    use crate::engine::gycast::{self, Gyp};
    let Some(Gyp::Way(w)) = gycast::gyp(g, p, c) else { return Ok(None) };
    let db = g.db.clone();
    let d = db.get(c);
    if d.land
        || special(g, c)
        || d.tag(Tag::Rem)
        || d.tag(Tag::Wipe)
        || d.tag(Tag::Ctr)
        || crate::impls::vivi_cards::ai_own_options(g, c)
    {
        return Ok(None);
    }
    if crate::engine::cast::has_compiled_cost(g, c) && !additional_cost(g, p, c, true)? {
        return Ok(None);
    }
    if !castable(g, p, c, "mgy") || gycast::extra_ok(g, p, &w).is_none() {
        return Ok(None);
    }
    let Some(u) = card_utility(g, p, s, c) else { return Ok(None) };
    let (cg, cp) = cost_of(g, p, c).parts();
    if !can_pay_price(g, p, c, cg, &cp, false) {
        return Ok(None);
    }
    Ok(Some(Opt {
        utility: u - gycast::EXILED_PEN,
        label: format!("{} (graveyard: {})", d.name, gycast::label(g, &w)),
        act: Some(Action::Cast { card: c, zone: Some("gyp") }),
    }))
}

/// --- gycast: every way the AI has to cast graveyard card c now, under the permission `gycast::gyp` finds (for a card Emet-Selch's
/// trigger lets it cast, or one Vohar, Bösium Strip or Dralnu would give it, weighed under `gycast::with_now`): the removal,
/// wipe, generic and X-drain options for that one card. Not recursive: it reads no `main_options`, so a permission's own
/// activation (Strip, Vohar, Dralnu) never offers itself
pub fn gy_card_options(g: &mut Game, p: PlayerId, s: &Situation, c: CardId) -> Res<Vec<Opt>> {
    let is_c = |o: &Opt| {
        matches!(&o.act, Some(Action::Removal { card, .. } | Action::Wipe { card, .. } | Action::Cast { card, .. })
            if *card == c)
    };
    let mut out: Vec<Opt> = vec![];
    if g.db.get(c).tag(Tag::Rem) {
        out.extend(removal_options(g, p, s).into_iter().filter(is_c));
    }
    if g.db.get(c).tag(Tag::Wipe) {
        out.extend(wipe_options(g, p, s, false).into_iter().filter(is_c));
    }
    out.extend(gyp_generic(g, p, s, c)?);
    if matches!(&*g.db.get(c).name, "Exsanguinate" | "Debt to the Deathless") {
        out.extend(crate::impls::yshtola::x_drain_gy_option(g, p, c));
    } else if &*g.db.get(c).name == crate::impls::threats::TORMENT {
        out.extend(crate::impls::threats::torment_gy_option(g, p, c));
    }
    Ok(out)
}

/// --- gycast: the best play with graveyard card c if p could cast it from the graveyard now: under Emet-Selch's trigger resolving
/// (`src` Some) or weighed as granted by Vohar, Bösium Strip or Dralnu (`src` None). None: nothing to play
pub fn gy_best(g: &mut Game, p: PlayerId, c: CardId, src: Option<PermId>) -> Res<Option<Opt>> {
    let s = Situation::new(g, p);
    let opts = crate::engine::gycast::with_now(g, p, c, src, |g| gy_card_options(g, p, &s, c))?;
    Ok(opts.into_iter().max_by(|a, b| a.utility.total_cmp(&b.utility)))
}

/// --- gycast: what the best play with graveyard card c is worth to p if it could cast it from the graveyard now (None: nothing)
pub fn gy_value(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<f64>> {
    Ok(gy_best(g, p, c, None)?.map(|o| o.utility))
}

/// brain.main_options: every legal main-phase play for p right now; the last is "stop" (act None)
/// What a main phase of p's offers besides the casts of its cards (`main_options` without pricing and rating each
/// card, which is most of its cost): the activations `engine::shock` reads. Without `sorcery_later`, only what may be
/// used at instant speed
pub(crate) fn activation_options(g: &mut Game, p: PlayerId, sorcery_later: bool) -> Res<Vec<Opt>> {
    let s = Situation::new(g, p);
    let mut opts = vec![];
    if sorcery_later {
        opts.extend(special_options(g, p, &s, true)?);
        opts.extend(extra_options(g, p, &s, true, true));
    }
    if g.dsl_on {
        opts.extend(crate::dsl::ability_options(g, p, sorcery_later)?);
    }
    opts.extend(hook_options(g, p, &s, sorcery_later.then_some(true))?);
    if sorcery_later {
        super::rules::filter_options(g, p, &mut opts)?;
    }
    Ok(opts)
}

pub fn main_options(g: &mut Game, p: PlayerId, post: bool) -> Res<Vec<Opt>> {
    let s = Situation::new(g, p);
    let (hold_card, hold_v) = hold_value(g, p, &s);
    // --- c1b-engines: what "stop" is worth, as the end of this function computes it (the engine rule reads it)
    let stop_est =
        (if hold_card.is_some() { hold_v } else { -3.0 }) + crate::impls::t6_plans::hold_up(g, p).unwrap_or(0.0);
    let mut opts = vec![];
    let main = is_main(hand_key(g, p));
    let rsv = if !main && !post { pool::combat_reserve(g, p) } else { None };
    let mut cands: Vec<CardId> = g.player(p).hand.clone();
    let mut zoned: Vec<CardId> = g.player(p).cmds_in_zone().collect();
    zoned.sort_by_key(|&c| g.db.get(c).cmc); // two commanders: the cheaper first
    cands.extend(zoned);
    for c in cands {
        // what do_cast would refuse is not offered: an additional cost that can't be paid (Culling the Weak with no
        // creature), a lock, or a free spell Vexing Bauble or Chalice of the Void would counter
        if g.db.get(c).has_dsl() && !g.db.get(c).land && !additional_cost(g, p, c, true)? {
            continue;
        }
        if !g.db.get(c).land && cast_held_back(g, p, c, None)?.is_none() {
            continue;
        }
        let d = g.db.get(c);
        if d.land || crate::impls::vivi_cards::ai_own_options(g, c) || crate::engine::removal::x_aimed(g, c) {
            continue;
        }
        let zone = if g.player(p).hand.contains(&c) { "hand" } else { "cmd" };
        if g.cast_checks() && !castable(g, p, c, zone) {
            continue;
        }
        if d.tag(Tag::Needsac) && spare_creature(g, p).is_none() {
            continue; // Diabolic Intent with nothing to sacrifice: do_cast would refuse it
        }
        if crate::engine::cast::lacks_targets(g, p, c, &crate::state::Ctx::default()) {
            continue; // no target it must have (CR 601.2c)
        }
        if crate::impls::slotted::nothing_to_aim(g, p, c) {
            continue; // legal with no target ("up to", "any number of"), but it would do nothing
        }
        let Some(mut u) = card_utility(g, p, &s, c) else { continue };
        let cost = cost_of(g, p, c);
        g.pay_for = Some(c);
        let ok = can_pay_price(g, p, c, cost.generic(), cost.pips(), d.tag(Tag::Convoke));
        g.pay_for = None;
        if !ok {
            continue;
        }
        // Tier 6 near a win, or an opposing commander one card from its combo: the answer stays up
        let near = if crate::impls::t6_plans::is_t6(g, p) { s.combo_near } else { s.cmdr_combo };
        let mut engine_floor = None;
        if crate::engine::mana::ritual_net(g, p, c) <= 0 {
            let mut pen = reserve_penalty(g, p, c, hold_card, hold_v, near); // --- ai-fix: C: a ritual adds more than it spends
            // --- c1b-engines: a Tier 6 draw engine is cast early whatever it leaves for the held answer; and it is
            // never outvoted by "stop" while the held answer stays payable (see `engine_rule`). `near` there is the
            // archenemy reading only: an opposing commander that is a combo piece (`cmdr_combo`) is on the table of
            // every cEDH pod, Kinnan or Thrasios or Tymna alone proves nothing

            if let Some(engine) = engine_rule(g, p, c, &s, s.combo_near) {
                if engine.early {
                    pen = 0.0;
                }
                if pen == 0.0 {
                    engine_floor = Some((stop_est + ENGINE_MARGIN, engine.early));
                }
            }
            u -= pen;
        }
        if let Some((rg, rp)) = &rsv
            && !can_pay(g, p, cost.generic() + rg, &format!("{}{rp}", cost.pips()), false)
        {
            u -= 6.0; // outside decks: mana kept for combat (ninjutsu)
        }
        if d.creature
            && (d.tag(Tag::Flash)
                || (crate::impls::t6_blue::static_flash(g, p, true) && !crate::impls::t6_blue::flash_turn_grant(g, p)))
            && !g.player(p).is_commander(c)
            && s.danger < 0.8
        {
            u -= 1.5; // flash: better at the end of the turn before yours
        }
        if let Some((floor, early)) = engine_floor
            && (early || !d.creature || !d.tag(Tag::Flash))
        {
            u = u.max(floor); // --- c1b-engines: the engine is cast before "stop"; a flash creature only on curve
        }
        opts.push(Opt { utility: u, label: d.name.to_string(), act: Some(Action::Cast { card: c, zone: None }) });
    }
    if g.player(p).yawg {
        // Yawgmoth's Will: spells from the graveyard (reanimation has its own path)
        for c in g.player(p).gy.clone() {
            let d = g.db.get(c);
            if d.land
                || !g.player(p).yawg_gy.contains(&c)
                || special(g, c)
                || crate::impls::vivi_cards::ai_own_options(g, c)
            {
                continue;
            }
            let Some(u) = card_utility(g, p, &s, c) else { continue };
            let (cg, cp) = cost_of(g, p, c).parts();
            if !can_pay_price(g, p, c, cg, &cp, false) {
                continue;
            }
            opts.push(Opt {
                utility: u,
                label: format!("{} (Yawgmoth's Will)", d.name),
                act: Some(Action::Cast { card: c, zone: Some("yawg") }),
            });
        }
    }
    // --- gycast: the instants and sorceries p may cast from the graveyard under a way (Vohar's grant, Bösium Strip)
    for c in g.player(p).gy.clone() {
        opts.extend(gyp_generic(g, p, &s, c)?);
    }
    opts.extend(removal_options(g, p, &s));
    opts.extend(wipe_options(g, p, &s, false));
    opts.extend(special_options(g, p, &s, post)?);
    opts.extend(extra_options(g, p, &s, post, true));
    opts.extend(crate::cardcode::breach_gc_options(g, p)?);
    opts.extend(crate::impls::breach_line::breach_options(g, p, post)?); // the whole Breach line, when it finishes the table
    if g.dsl_on {
        opts.extend(crate::dsl::ability_options(g, p, true)?);
    }
    opts.extend(hook_options(g, p, &s, Some(post))?);
    if !post {
        hold_back_attackers(g, p, &mut opts)?;
    }
    super::rules::filter_options(g, p, &mut opts)?; // --- phase4-rules
    drop_refused_casts(g, p, &mut opts)?;
    gandalf_hold(g, p, &s, &mut opts);
    let mut stop_u = if hold_card.is_some() { hold_v } else { -3.0 };
    if let Some(u) = crate::impls::t6_plans::hold_up(g, p) {
        stop_u += u; // a Tier 6 deck's plan slot: pass with the mana up (or develop)
    }
    if rsv.is_some() {
        stop_u = stop_u.max(4.5); // ninjutsu window: go to combat, cast after
    }
    // The Fire Crystal (AI_CRYSTAL_HOLD): keep {4}{R}{R} up for the end-of-turn copy. A cast that would leave it unpayable
    // loses a share of the hold's worth; once nothing that keeps the reserve beats "stop", "stop" is worth the hold
    if let Some(h) = crate::impls::karn_gilded_cards::crystal_hold(g, p, s.danger) {
        let mut other = false;
        for o in opts.iter_mut() {
            match &o.act {
                Some(Action::Cast { card, .. })
                    if crate::impls::karn_gilded_cards::crystal_reserve_broken(g, p, *card) =>
                {
                    o.utility -= crate::impls::karn_gilded_cards::FC_HOLD_PEN * h;
                }
                Some(_) => other |= o.utility > stop_u, // a play that keeps the reserve and beats today's stop
                None => {}
            }
        }
        if !other {
            stop_u = stop_u.max(h);
            crate::impls::karn_gilded_cards::note_hold(g, p);
        }
    }
    // no play takes p's last life (what it takes is read from the play itself, tried on a copy)
    opts.retain(|o| o.act.as_ref().is_none_or(|a| !super::guards::kills_player(g, p, a)));
    // no play draws p out of their library (mandatory triggers and loops counted). On a crowded board only the play that
    // is taken is tried (`take_offered`)
    if super::guards::draw_risk(g, p) && !super::guards::crowded(g) {
        let mut kept = vec![];
        for o in opts {
            if o.act.as_ref().is_none_or(|a| !super::guards::draws_out(g, p, a)) {
                kept.push(o);
            }
        }
        opts = kept;
    }
    let label = if hold_card.is_some() { "stop (hold mana)" } else { "stop" };
    opts.push(Opt { utility: stop_u, label: label.into(), act: None });
    Ok(opts)
}

// ------------------------------------------------------------------ creatures that tap for mana, or attack
/// what a play that leaves lethal damage unmade is worth less: more than any ordinary play, so combat comes first
pub const LETHAL_HELD_BACK: f64 = 20.0;

/// One way this turn's attack kills an opponent: `need` of life, of one commander's damage, or of poison
struct Way {
    need: i64,
    /// the attackers that add to it, the largest first
    hits: Vec<Hit>,
}

struct Hit {
    m: PermId,
    hit: i64,
    /// what a block takes off: all of it, or of a trampler's, the blocker's toughness (of its one possible blocker)
    stopped: i64,
    /// a trampler that two or more creatures can block: how much it must assign to each, in `Way::kills`' terms
    trample: Option<Soak>,
    /// the untapped creatures that can block it
    blockers: Vec<usize>,
}

/// what a trampler must assign to its blockers before the rest goes through (CR 702.19b): each one's toughness, or 1
/// with deathtouch, times what its damage is multiplied by
struct Soak(Vec<i64>);

/// the most steps `Way::stops` searches; past them it says the attack is stopped
const BLOCK_SEARCH_LIMIT: u32 = 100_000;

impl Way {
    /// does the attack of `sent` (indices into `hits`) kill? Each untapped blocker blocks one of them, so that as much
    /// as possible is stopped
    fn kills(&self, sent: &[usize]) -> bool {
        let total: i64 = sent.iter().map(|&i| self.hits[i].hit).sum();
        if total < self.need {
            return false;
        }
        if sent.iter().any(|&i| self.hits[i].trample.is_some()) {
            return !self.stops(sent, total - self.need + 1);
        }
        // the attackers in the order of what a block stops, each given a blocker if the earlier ones leave one (a chain
        // of swaps may free it)
        let mut order: Vec<usize> = sent.to_vec();
        order.sort_by_key(|&i| std::cmp::Reverse(self.hits[i].stopped));
        let mut blocks: std::collections::HashMap<usize, usize> = std::collections::HashMap::new();
        let mut left = total;
        for &i in &order {
            if self.block(i, &mut blocks, &mut std::collections::HashSet::new()) {
                left -= self.hits[i].stopped;
                if left < self.need {
                    return false;
                }
            }
        }
        true
    }

    /// can blocks take `want` or more off the attack of `sent`? A trampler may get any number of blockers, their
    /// toughness summed; any other attacker one
    fn stops(&self, sent: &[usize], want: i64) -> bool {
        // each blocker's choices: (attacker's place in `sent`, what its block of that attacker takes off at most)
        let mut by: std::collections::BTreeMap<usize, Vec<(usize, i64)>> = std::collections::BTreeMap::new();
        for (at, &i) in sent.iter().enumerate() {
            let h = &self.hits[i];
            for &b in &h.blockers {
                let most = h.trample.as_ref().map_or(h.stopped, |s| s.0[b].min(h.hit));
                if most > 0 {
                    by.entry(b).or_default().push((at, most));
                }
            }
        }
        let mut choices: Vec<Vec<(usize, i64)>> = by.into_values().collect();
        // the blockers that can take most first; alike ones together
        choices.sort_by_cached_key(|c| (std::cmp::Reverse(c.iter().map(|x| x.1).max()), c.clone()));
        let mut rest = vec![0i64; choices.len() + 1];
        for k in (0..choices.len()).rev() {
            rest[k] = rest[k + 1] + choices[k].iter().map(|x| x.1).max().unwrap_or(0);
        }
        let mut left: Vec<i64> = sent.iter().map(|&i| self.hits[i].hit).collect();
        let mut steps = 0;
        self.block_more(&choices, &rest, &mut left, (0, 0), want, &mut steps)
    }

    /// `stops` from blocker `k` on (alike blockers choose in order: not before choice `from`)
    #[allow(clippy::too_many_arguments)]
    fn block_more(
        &self,
        choices: &[Vec<(usize, i64)>],
        rest: &[i64],
        left: &mut [i64],
        (k, from): (usize, usize),
        want: i64,
        steps: &mut u32,
    ) -> bool {
        if want <= 0 {
            return true;
        }
        *steps += 1;
        if *steps > BLOCK_SEARCH_LIMIT {
            return true;
        }
        if k == choices.len() || rest[k] < want || left.iter().sum::<i64>() < want {
            return false;
        }
        let alike = |a: usize, b: usize| choices.get(a) == choices.get(b);
        for (n, &(at, most)) in choices[k].iter().enumerate().skip(from) {
            let off = most.min(left[at]);
            if off == 0 {
                continue;
            }
            left[at] -= off;
            let next = if alike(k, k + 1) { n } else { 0 };
            let found = self.block_more(choices, rest, left, (k + 1, next), want - off, steps);
            left[at] += off;
            if found {
                return true;
            }
        }
        // or this blocker stays out (and so do those alike it)
        let mut after = k + 1;
        while alike(k, after) {
            after += 1;
        }
        self.block_more(choices, rest, left, (after, 0), want, steps)
    }

    fn block(
        &self,
        i: usize,
        blocks: &mut std::collections::HashMap<usize, usize>,
        seen: &mut std::collections::HashSet<usize>,
    ) -> bool {
        for &b in &self.hits[i].blockers {
            if !seen.insert(b) {
                continue;
            }
            let other = blocks.get(&b).copied();
            if other.is_none_or(|j| self.block(j, blocks, seen)) {
                blocks.insert(b, i);
                return true;
            }
        }
        false
    }
}

/// An opponent this turn's attack can kill, and how
struct Lethal {
    q: PlayerId,
    /// the generic mana each attacker costs (Propaganda)
    tax: u32,
    /// the most creatures that may attack them (Crawlspace)
    cap: usize,
    ways: Vec<Way>,
}

/// a way to kill not yet checked against blockers: what it needs, and each attacker's part with whether it tramples
type Wanted = (i64, Vec<(PermId, i64, bool)>);

/// the mana left after a play, each unit with the creature that would tap for it
type Spare = Vec<(Option<PermId>, u32)>;

impl Lethal {
    /// can the attack still kill with the creatures `tapped` used up and `spare` left for an attack tax?
    fn kills(&self, tapped: &[PermId], spare: &Spare) -> bool {
        self.ways.iter().any(|w| {
            let sent: Vec<usize> =
                (0..w.hits.len()).filter(|&i| !tapped.contains(&w.hits[i].m)).take(self.cap).collect();
            if self.tax == 0 {
                return w.kills(&sent);
            }
            // the most of them the tax can be paid for, by mana that is no attacker's own
            (1..=sent.len())
                .rev()
                .find(|&k| {
                    let mana: u32 = spare
                        .iter()
                        .filter(|u| u.0.is_none_or(|m| !sent[..k].iter().any(|&i| w.hits[i].m == m)))
                        .map(|u| u.1)
                        .fold(0, u32::saturating_add);
                    mana >= self.tax.saturating_mul(k as u32)
                })
                .is_some_and(|k| w.kills(&sent[..k]))
        })
    }
}

/// the permanent that taps for unit w, when it is a creature (an animated land included)
fn mana_creature(g: &Game, w: &crate::engine::mana::Unit) -> Option<PermId> {
    use crate::engine::mana::Source;
    match w.src {
        Source::Perm(m) | Source::Scion(m) | Source::Priest(m, _) if g.is_creature(m) => Some(m),
        Source::Land(l) => crate::engine::mana::animated_body(g, l),
        _ => None,
    }
}

/// the mana of `units` a payment (`used`, or nothing) leaves for an attack tax (floating mana empties before combat)
fn spare_of(g: &Game, units: &[crate::engine::mana::Unit], used: &[u32]) -> Spare {
    units
        .iter()
        .enumerate()
        .filter(|(i, w)| used.get(*i).is_none_or(|&n| n == 0) && !matches!(w.src, crate::engine::mana::Source::Pool(_)))
        .map(|(_, w)| (mana_creature(g, w), crate::engine::mana::net_amt(g, units, w)))
        .collect()
}

/// the opponents p's attack can kill this turn (life, 21 damage of one commander, 10 poison), by the restrictions combat
/// itself uses: attack locks, fliers barred, blockers, attack taxes and caps, players who can't lose
fn lethal_attacks(g: &Game, p: PlayerId, attackers: &[(PermId, i32)]) -> Vec<Lethal> {
    use crate::engine::combat;
    if crate::impls::t6_stax::attack_lock(g) {
        return vec![];
    }
    let fiery = i64::from(combat::fiery(g, p));
    // each attacker's damage, poison, and whether it is a commander or tramples (worked out once for every opponent)
    let each: Vec<(PermId, i64, i64, bool, bool)> = attackers
        .iter()
        .map(|&(m, power)| {
            let strikes = if combat::double_strike(g, m) { 2 } else { 1 };
            let damage = i64::from(power.max(0)).saturating_mul(strikes).saturating_mul(fiery);
            (m, damage, i64::from(combat::poison_hit(g, m)), g.perm(m).is_cmd, combat::kw(g, m, "trample"))
        })
        .collect();
    let cant_lose = |q: PlayerId| {
        g.player(q).life_locked
            || crate::impls::t0_giada::cant_lose(g, q)
            || crate::impls::t6_stax::grace_active(g, q)
            || crate::impls::tymna_cards::unlife(g, q)
    };
    g.opps(p)
        .filter(|&q| g.player(q).alive && !cant_lose(q))
        .filter_map(|q| {
            let at: Vec<&(PermId, i64, i64, bool, bool)> =
                each.iter().filter(|a| !crate::impls::t0_anikthea::flyer_barred(g, a.0, q)).collect();
            // (the ways that would kill with nothing in the path: the blocks are only worked out for those)
            let mut wanted: Vec<Wanted> = vec![];
            let life = at.iter().filter(|a| !combat::kw(g, a.0, "infect")).map(|a| (a.0, a.1, a.4)).collect();
            wanted.push((i64::from(g.player(q).life.max(1)), life));
            if crate::engine::repl::poison_ok(g, q) {
                let poison = at.iter().filter(|a| a.2 > 0).map(|a| (a.0, a.2, a.4)).collect();
                wanted.push((i64::from(10 - g.player(q).poison as i32).max(1), poison));
            }
            for a in at.iter().filter(|a| a.3) {
                let need = i64::from(21 - crate::engine::values::cmd_dmg_by(g, q, p, a.0)).max(1);
                wanted.push((need, vec![(a.0, a.1, a.4)]));
            }
            wanted.retain(|w| w.1.iter().map(|a| a.1).fold(0, i64::saturating_add) >= w.0);
            if wanted.is_empty() {
                return None;
            }
            let blockers: Vec<PermId> = g
                .player(q)
                .perms
                .iter()
                .copied()
                .filter(|&b| g.is_creature(b) && !g.perm(b).tapped && !g.perm(b).phased)
                .collect();
            let mut can: std::collections::HashMap<PermId, Vec<usize>> = std::collections::HashMap::new();
            let ways = wanted
                .into_iter()
                .map(|(need, hits)| {
                    let mut hits: Vec<Hit> = hits
                        .into_iter()
                        .map(|(m, hit, tramples)| {
                            let by = can
                                .entry(m)
                                .or_insert_with(|| {
                                    (0..blockers.len()).filter(|&b| combat::can_block(g, blockers[b], m)).collect()
                                })
                                .clone();
                            let deathtouch = tramples && combat::kw(g, m, "deathtouch");
                            let soak = |b: usize| {
                                let t = i64::from(etgh(g, blockers[b]).max(0));
                                (if deathtouch { t.min(1) } else { t }).saturating_mul(fiery)
                            };
                            let stopped = match (tramples, by.first()) {
                                (true, Some(&b)) => hit.min(soak(b)),
                                _ => hit,
                            };
                            let trample =
                                (tramples && by.len() > 1).then(|| Soak((0..blockers.len()).map(soak).collect()));
                            Hit { m, hit, stopped, trample, blockers: by }
                        })
                        .collect();
                    hits.sort_by_key(|h| std::cmp::Reverse(h.hit));
                    Way { need, hits }
                })
                .collect();
            let (tax, cap) = combat::attack_restrictions(g, p, q);
            let cap = cap.map_or(usize::MAX, |c| c.max(0) as usize);
            Some(Lethal { q, tax: tax.max(0) as u32, cap, ways })
        })
        .collect()
}

/// a play that is part of a win: a combo line's own action
fn is_combo(label: &str) -> bool {
    [
        "combo: ",
        "Doomsday (",
        "self-deck win: ",
        "Fblthp line",
        "Underworld Breach line",
        "Altar + Skeleton + Pawn loop",
    ]
    .iter()
    .any(|c| label.starts_with(c))
}

/// A main-phase play that taps creatures for mana leaves them out of this turn's attack: an ordinary play is worth a
/// little less for each attacker it takes, and much less when the attack no longer kills after it (the creatures, or the
/// mana an attack tax needs, are used up). A combo, the casts of a ready line and their protection are never marked
/// down, and no source is ever hidden from a payment or a win check.
fn hold_back_attackers(g: &mut Game, p: PlayerId, opts: &mut [Opt]) -> Res<()> {
    use crate::engine::mana::{Unit, attack_weight_of, mana_units, plan_pay, unit_attack};
    if g.active != Some(p) {
        return Ok(());
    }
    let units = mana_units(g, p, false);
    let taxed = g.opps(p).any(|q| crate::engine::combat::attack_restrictions(g, p, q).0 > 0);
    if !taxed && !units.iter().any(|w| mana_creature(g, w).is_some()) {
        return Ok(()); // no creature is a mana source, and combat costs no mana
    }
    /// what a payment uses
    struct Play {
        option: usize,
        /// the creatures it taps, with what each would have attacked for
        tapped: Vec<(PermId, u32)>,
        spare: Spare,
    }
    let pay_with = |g: &Game, option: usize, units: &[Unit], generic: u32, pips: &str| -> Option<Play> {
        let (used, _) = plan_pay(g, units, generic, pips)?;
        let tapped: Vec<(PermId, u32)> = units
            .iter()
            .zip(&used)
            .filter(|x| *x.1 > 0)
            .filter_map(|(w, _)| mana_creature(g, w).map(|m| (m, unit_attack(g, w))))
            .collect();
        // (a payment matters if it takes a creature, or mana an attack tax may need)
        let matters = !tapped.is_empty() || taxed && used.iter().any(|&n| n > 0);
        matters.then(|| Play { option, tapped, spare: spare_of(g, units, &used) })
    };
    let mut plays: Vec<Play> = vec![];
    let mut abilities: Vec<usize> = vec![];
    let mut plans: Vec<(usize, crate::hooks::PlanFn, i64)> = vec![];
    for (i, o) in opts.iter().enumerate() {
        let cost = match o.act.as_ref() {
            Some(
                Action::Cast { card, .. }
                | Action::Removal { card, .. }
                | Action::Wipe { card, .. }
                | Action::Face { card, .. },
            ) => {
                let (cg, cp) = cost_of(g, p, *card).parts();
                g.pay_for = Some(*card);
                let us = mana_units(g, p, false);
                plays.extend(pay_with(g, i, &us, cg, &cp));
                g.pay_for = None;
                continue;
            }
            Some(Action::Dsl { src, idx }) => match &g.db.get(g.perm(*src).card()).abilities[*idx as usize] {
                crate::dsl::model::Ability::Activated { cost, .. } => Some(crate::dsl::ability_mana(g, p, *src, cost)),
                _ => None,
            },
            Some(Action::Equip { n, .. }) => Some((*n, String::new())),
            Some(Action::Clue) => Some((crate::impls::t45_urza_yawgmoth::clue_cost(g, p), String::new())),
            Some(Action::Ability { .. }) => {
                abilities.push(i);
                None
            }
            Some(Action::Plan { f, arg }) => {
                if !is_combo(&o.label) {
                    plans.push((i, *f, *arg));
                }
                None
            }
            _ => None,
        };
        if let Some((cg, cp)) = cost {
            plays.extend(pay_with(g, i, &units, cg, &cp));
        }
    }
    if plays.is_empty() && abilities.is_empty() && plans.is_empty() {
        return Ok(());
    }
    let attackers = crate::engine::combat::ai_attackers(g, p);
    let tappable: std::collections::HashSet<PermId> = {
        let mana: std::collections::HashSet<PermId> = units.iter().filter_map(|w| mana_creature(g, w)).collect();
        attackers.iter().map(|a| a.0).filter(|m| mana.contains(m)).collect()
    };
    if tappable.is_empty() && !taxed {
        return Ok(());
    }
    let mut lethal = lethal_attacks(g, p, &attackers);
    let all = spare_of(g, &units, &[]);
    lethal.retain(|l| l.kills(&[], &all));
    let breaks = |tapped: &[PermId], spare: &Spare| lethal.iter().any(|l| !l.kills(tapped, spare));
    let mut prices: Vec<(usize, f64)> = vec![];
    for play in plays {
        let tapped: Vec<PermId> = play.tapped.iter().map(|t| t.0).filter(|m| tappable.contains(m)).collect();
        let weight: u32 = play.tapped.iter().filter(|t| tappable.contains(&t.0)).map(|t| t.1).sum();
        let cost = if breaks(&tapped, &play.spare) { LETHAL_HELD_BACK } else { 0.25 * f64::from(weight) };
        prices.push((play.option, cost));
    }
    // A card-code ability has no cost written on its option: ask the hooks of those permanents once more with the
    // attackers kept untapped. One that is no longer offered needs their mana.
    let kept_home: Vec<PermId> = attackers.iter().map(|a| a.0).filter(|m| tappable.contains(m)).collect();
    let ability_price = if abilities.is_empty() || kept_home.is_empty() {
        0.0
    } else {
        let spare: Spare = all.iter().copied().filter(|u| u.0.is_none_or(|m| !tappable.contains(&m))).collect();
        if breaks(&kept_home, &spare) {
            LETHAL_HELD_BACK
        } else {
            let weights = attackers.iter().filter(|a| tappable.contains(&a.0));
            0.25 * f64::from(weights.map(|&(m, power)| attack_weight_of(g, m, power)).min().unwrap_or(0))
        }
    };
    if ability_price > 0.0 {
        let srcs: Vec<PermId> = abilities
            .iter()
            .filter_map(|&i| match opts[i].act {
                Some(Action::Ability { src, .. }) => Some(src),
                _ => None,
            })
            .collect();
        let kept = g.keep_untapped.len();
        g.keep_untapped.extend(kept_home.iter().copied());
        let again = ability_options_of(g, p, &srcs);
        g.keep_untapped.truncate(kept);
        let (again, asked) = again?;
        for i in abilities {
            if let Some(Action::Ability { src, f, arg }) = opts[i].act
                && asked.contains(&src)
                && !again.iter().any(|o| {
                    matches!(o.act, Some(Action::Ability { src: s2, f: f2, arg: a2 })
                        if s2 == src && a2 == arg && f2 as usize == f as usize)
                })
            {
                prices.push((i, ability_price));
            }
        }
    }
    // A plan's play has no cost written on its option either: play it on a copy and look at the attack afterwards
    if !lethal.is_empty() {
        for (i, f, arg) in plans {
            let mut g2 = crate::ai::search::blind_copy(g, p);
            g2.in_search = true;
            if f(&mut g2, p, arg).is_err() || lethal.iter().any(|l| !g2.player(l.q).alive) {
                continue;
            }
            let after = lethal_attacks(&g2, p, &crate::engine::combat::ai_attackers(&g2, p));
            let spare = spare_of(&g2, &mana_units(&g2, p, false), &[]);
            if lethal.iter().any(|l| !after.iter().any(|a| a.q == l.q && a.kills(&[], &spare))) {
                prices.push((i, LETHAL_HELD_BACK));
            }
        }
    }
    // the casts of a line that is ready now (or of a card that wins by itself), and the protection for them, are part
    // of the win
    if prices.iter().any(|&(i, c)| c > 0.0 && matches!(opts[i].act, Some(Action::Cast { .. }))) {
        let ready = crate::impls::combos::ready_lines(g, p);
        let alone = |c: CardId| crate::impls::combos::wins_on_its_own(g, p, c);
        let winning = !ready.is_empty() || g.player(p).hand.iter().any(|&c| alone(c));
        prices.retain(|&(i, _)| match opts[i].act {
            Some(Action::Cast { card, .. }) => {
                !(alone(card)
                    || winning && g.db.get(card).tag(Tag::Prot)
                    || ready.iter().any(|line| line.1.contains(&card)))
            }
            _ => true,
        });
    }
    for (i, c) in prices {
        opts[i].utility -= c;
    }
    Ok(())
}

/// the options of the permanents `srcs` alone, and which of them were asked (a permanent with no option hook of its
/// own and not a land is not)
fn ability_options_of(g: &mut Game, p: PlayerId, srcs: &[PermId]) -> Res<(Vec<Opt>, Vec<PermId>)> {
    let mut o = vec![];
    let mut asked = vec![];
    if !g.hooks.is_empty() {
        for (src, imp) in crate::engine::hooks::hooked(g, Event::Options) {
            if srcs.contains(&src) && g.perm(src).owner == p {
                asked.push(src);
                o.extend(crate::engine::mana::for_ability(g, src, |g| (imp.options.unwrap())(g, src, p, Some(false)))?);
            }
        }
    }
    let lands: Vec<PermId> = srcs.iter().copied().filter(|l| g.player(p).lands.contains(l)).collect();
    if !lands.is_empty() {
        o.extend(crate::cardcode::land_options(g, p, Some(false))?);
        asked.extend(lands);
    }
    Ok((o, asked))
}

fn labels(opts: &[Opt]) -> Vec<(f64, String)> {
    opts.iter().map(|o| (o.utility, o.label.clone())).collect()
}

// ------------------------------------------------------------------ c1b-engines: Tier 6 draw engines
/// --- c1b-engines: how much more an engine cast is worth than "stop" when the held answer stays payable. Passing with
/// mana that nothing needs is not a play: the 400-game traces (seed 900000) had Rhystic Study, Necropotence and the
/// others offered at 6 and lost to "stop (hold mana)" at 5.5-8 with a counter or Ad Nauseam in hand.
pub const ENGINE_MARGIN: f64 = 1.0;
/// --- c1b-engines: through this own turn an engine is cast even when it taps the mana of the held answer (real pilots
/// play Rhystic Study, Mystic Remora, Esper Sentinel and The One Ring on turns 1-3 into open mana)
pub const ENGINE_EARLY_TURN: u32 = 4;
/// --- c1b-engines: the draw and tax engines a Tier 6 deck casts early (the brief's list: `t6stats::FLOW_ENGINES` less
/// Ad Nauseam, a finisher, plus the creature engines)
pub const T6_ENGINES: [&str; 9] = [
    "Rhystic Study",
    "Mystic Remora",
    "Esper Sentinel",
    "Sylvan Library",
    "The One Ring",
    "Necropotence",
    "Faerie Mastermind",
    "Thrasios, Triton Hero",
    "Consecrated Sphinx",
];

/// --- c1b-engines: what `engine_rule` grants
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EngineRule {
    /// own turn 1-4: the reserve for a held answer does not count against the cast
    pub early: bool,
}

/// --- c1b-engines: a Tier 6 player's draw engine (not its commander) that no opponent is about to win against and
/// that does not take the mana of a line of its own that is ready: it is cast before "stop" while the held answer
/// stays payable, and early (`ENGINE_EARLY_TURN`) even when it does not. A plan that sets the card's priority to 0
/// holds it (`card_utility` is None, the rule is never asked).
pub fn engine_rule(g: &Game, p: PlayerId, c: CardId, s: &Situation, near: bool) -> Option<EngineRule> {
    if near || !crate::impls::t6_plans::is_t6(g, p) || g.player(p).is_commander(c) {
        return None;
    }
    if !T6_ENGINES.contains(&&*g.db.get(c).name) {
        return None;
    }
    if !crate::impls::combos::ready_lines(g, p).is_empty() {
        return None; // a line is ready: its mana comes first
    }
    Some(EngineRule { early: s.turn <= ENGINE_EARLY_TURN })
}

/// --- c1b-engines: trace only. A Tier 6 deck stopped in its main phase: print the nonland cards it could pay for and
/// what the cast logic made of each (its utility, or why it was not offered), with the stop's own utility. Reads the
/// game, never changes it, draws no random numbers.
fn stop_diag(g: &mut Game, p: PlayerId, opts: &[Opt], post: bool) {
    if g.log.is_none() || !(crate::impls::t6_plans::is_t6(g, p) || std::env::var_os("STOP_DIAG").is_some()) {
        return;
    }
    let s = Situation::new(g, p);
    let mut cands: Vec<CardId> = g.player(p).hand.clone();
    cands.extend(g.player(p).cmds_in_zone());
    let mut out = vec![];
    for c in cands {
        let d = g.db.get(c);
        if d.land {
            continue;
        }
        let cost = cost_of(g, p, c);
        g.pay_for = Some(c);
        let ok = can_pay_price(g, p, c, cost.generic(), cost.pips(), d.tag(Tag::Convoke));
        g.pay_for = None;
        if !ok {
            continue;
        }
        let zone = if g.player(p).hand.contains(&c) { "hand" } else { "cmd" };
        let why = if !castable(g, p, c, zone) {
            "not castable".to_string()
        } else {
            let prio = decks::deck_prio_f(g, p, c);
            match card_utility(g, p, &s, c) {
                Some(u) => match opts.iter().find(|o| o.label == *d.name) {
                    Some(o) => format!("u {u:.1} (offered {:.1}, prio {prio})", o.utility),
                    None => format!("u {u:.1} (not offered, prio {prio})"),
                },
                None => format!("no utility (prio {prio})"),
            }
        };
        out.push(format!("{}: {why}", d.name));
    }
    if out.is_empty() {
        return;
    }
    let stop_u = opts.iter().find(|o| o.act.is_none()).map_or(0.0, |o| o.utility);
    let n = g.player(p).name;
    let (hc, hv) = hold_value(g, p, &s);
    let hold = hc.map_or("none".to_string(), |c| format!("{} {hv:.1}", g.db.get(c).name));
    let plan = crate::impls::t6_plans::hold_up(g, p).unwrap_or(0.0);
    let near = s.combo_near;
    let (mana, hand) = (s.mana, s.hand);
    crate::glog!(
        g,
        "      [{n} stops{} (u {stop_u:.1}; hold {hold}, plan {plan:.1}, near {near}), mana {mana}, hand {hand}; payable: {}]",
        if post { " in main 2" } else { "" },
        out.join("; ")
    );
}

thread_local! {
    /// the offer check, on when `Some`: every play offered at a main phase or an end of turn is tried on a copy of the
    /// game in which no opponent holds an answer, and one that is not carried out is noted here, by its name
    pub static REFUSED: std::cell::RefCell<Option<std::collections::BTreeMap<String, String>>> =
        const { std::cell::RefCell::new(None) };
}

/// an offer asks what its play asks: a cast that would be refused as it is made is not offered
fn drop_refused_casts(g: &mut Game, p: PlayerId, opts: &mut Vec<Opt>) -> Res {
    if !crate::human::is_human(g, p) {
        for i in (0..opts.len()).rev() {
            if let Some(Action::Cast { card, zone }) = opts[i].act
                && play_refuses(g, p, card, zone)?
            {
                opts.remove(i);
            }
        }
    }
    Ok(())
}

/// `REFUSED`'s check of the offers `opts`: what an offer asks has to be what its play asks
pub fn check_offers(g: &Game, p: PlayerId, opts: &[Opt]) -> Res {
    if REFUSED.with(|r| r.borrow().is_none()) {
        return Ok(());
    }
    for o in opts {
        let Some(a) = &o.act else { continue };
        // refused both as the game stands and with the opponents holding Islands only (so: not by an answer of theirs)
        let tried = |answers: bool| -> Res<bool> {
            let mut t = g.clone();
            t.log = None;
            t.audit = None;
            if let Some(island) = t.db.id("Island").filter(|_| !answers) {
                for q in t.opps(p).collect::<Vec<_>>() {
                    let pl = t.player_mut(q);
                    pl.hand.fill(island);
                    pl.library.fill(island);
                }
            }
            // (a player its own cost killed played it)
            Ok(act::perform(&mut t, p, a)? || !t.player(p).alive)
        };
        // (nor is a cast refused because its payment would kill its caster: `guards::kills_caster` asks that as the cast
        // is made, not as it is offered)
        let kills = || -> Res<bool> {
            let mut t = g.clone();
            (t.log, t.audit, t.tolling) = (None, None, true);
            let done = act::perform(&mut t, p, a)?;
            crate::engine::life::check_state(&mut t)?;
            Ok(done && !t.player(p).alive)
        };
        if !tried(true)? && !tried(false)? && !kills()? {
            let board: Vec<&str> = g.player(p).perms.iter().map(|&m| g.perm(m).name).collect();
            let lands: Vec<&str> = g.player(p).lands.iter().map(|&m| g.perm(m).name).collect();
            let hand: Vec<&str> = g.player(p).hand.iter().map(|&c| &*g.db.get(c).name).collect();
            let at = format!("{}; lands {lands:?}; perms {board:?}; hand {hand:?}", g.player(p).key);
            REFUSED.with(|r| {
                if let Some(seen) = r.borrow_mut().as_mut() {
                    seen.entry(o.label.clone()).or_insert(at);
                }
            });
        }
    }
    Ok(())
}

/// make a play `main_options` offered (`act::perform`): on a crowded board it has not been tried yet, and one that would
/// draw p out is not made
pub(crate) fn take_offered(g: &mut Game, p: PlayerId, a: &Action) -> Res<bool> {
    if super::guards::draws_out_as_taken(g, p, a) {
        return Ok(false);
    }
    act::perform(g, p, a)
}

/// brain.main: p's main phase. The look-ahead picks when it's on; otherwise (or if its pick can't be made) the
/// heuristic samples an order and makes the first play that works.
pub fn main(g: &mut Game, p: PlayerId, post: bool) -> Res {
    // the extra turn a play-out chose: it attacks first, with what it was chosen with (the card drawn there was unknown to
    // the play-out, and paying for it could tap an attacker)
    if !post && g.doomed_turn == Some(p) && g.player(p).played_out {
        return Ok(());
    }
    for _ in 0..18 {
        if g.over || !g.player(p).alive {
            return Ok(());
        }
        g.tick()?;
        let mut opts = main_options(g, p, post)?;
        check_offers(g, p, &opts)?;
        crate::gf_audit::decision(g, p, &opts); // --- ai-audit
        // --- ai-planner: the line planner comes first for a Tier 6 deck: the first play of a plan that wins this turn,
        // else of one that leaves a line ready next turn, is made now, and the plan is made again at the next decision.
        // A next-turn plan that starts with an instant tutor keeps the tutor's mana up for the end-of-turn window.
        if super::planner::applies(g, p) {
            use super::planner::{Decision, describe, label};
            match super::planner::decide(g, p)? {
                Decision::Play { step, plan, why: when } => {
                    let lbl = label(g, step);
                    let (n, seq) = (g.player(p).name, describe(g, &plan));
                    crate::glog!(g, "      [{n} decides: {lbl} [plan: {seq}; {when}]]");
                    let done = super::planner::perform(g, p, step)?;
                    let k = match (when == super::planner::WINS, done) {
                        (true, true) => "plan|this_turn_played",
                        (true, false) => "plan|this_turn_play_failed",
                        (false, true) => "plan|next_turn_played",
                        (false, false) => "plan|next_turn_play_failed",
                    };
                    super::planner::bump(g, p, k);
                    if done {
                        crate::t6stats::speed_decided(g, p, &lbl);
                        crate::gf_audit::acted(g, p, &lbl); // --- ai-audit
                        continue;
                    }
                }
                Decision::Reserve { tutor, plan } => {
                    let (n, t, seq) = (g.player(p).name, g.db.get(tutor).name.to_string(), describe(g, &plan));
                    crate::glog!(g, "      [{n} keeps mana for {t} [plan: {seq}; at the end of the turn before ours]]");
                    opts = super::planner::reserve(g, p, tutor, super::planner::pay_x(g, p, plan[0]), opts);
                    super::planner::bump(g, p, "plan|reserve");
                }
                Decision::None => {}
            }
        }
        if crate::impls::t6_plans::is_t6(g, p)
            && let Some(i) = super::t6_table::must_option(g, p, &opts)
            && let Some(a) = &opts[i].act
        {
            // Tier 6: the plan's must-do play comes before the look-ahead
            let lbl = format!("{} [must]", opts[i].label);
            if take_offered(g, p, a)? {
                explain(g, p, &labels(&opts), &lbl, "decides");
                crate::gf_audit::acted(g, p, &lbl); // --- ai-audit
                continue;
            }
        }
        // --- phase4-search: inside a playout of an ISMCTS decision, the decider's own choices follow the tree
        if opts.len() >= 2
            && let Some(i) = if search::enabled(g, p) {
                search::choose(g, p, post, &opts)
            } else {
                super::ismcts::tree_pick(g, p, &opts)
            }
        {
            let o = &opts[i];
            let lbl = format!("{} [search]", o.label);
            explain(g, p, &labels(&opts), &lbl, "decides");
            let Some(a) = &o.act else {
                crate::gf_audit::stop(g, p, &opts, i, true); // --- ai-audit
                stop_diag(g, p, &opts, post);
                return Ok(());
            };
            if take_offered(g, p, a)? {
                crate::gf_audit::acted(g, p, &lbl); // --- ai-audit
                continue;
            }
        }
        let us: Vec<f64> = opts.iter().map(|o| o.utility).collect();
        let t = temp(g, p);
        let order = gumbel_order(&mut g.rng, &us, t);
        let mut acted = false;
        for i in order {
            let o = &opts[i];
            let Some(a) = &o.act else {
                explain(g, p, &labels(&opts), &o.label, "decides");
                crate::gf_audit::stop(g, p, &opts, i, false); // --- ai-audit
                stop_diag(g, p, &opts, post);
                return Ok(());
            };
            if take_offered(g, p, a)? {
                explain(g, p, &labels(&opts), &o.label, "decides");
                crate::gf_audit::acted(g, p, &o.label); // --- ai-audit
                acted = true;
                break;
            }
            // offered, but the engine couldn't make it (the next option in the order is tried)
            crate::glog!(g, "      ({} couldn't play {})", g.player(p).name, o.label);
        }
        if !acted {
            return Ok(());
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ attacks
/// how much more an opponent with Tergrid, God of Fright out draws attacks (a planeswalker about to ultimate: 3)
const TERGRID_ATTACK: f64 = 3.0;

/// brain.choose_defender: who p attacks: threat, a likely kill, a grudge, blockers, attack taxes, play style
pub fn choose_defender(g: &mut Game, p: PlayerId) -> PlayerId {
    let mut opps: Vec<PlayerId> = g.opps(p).filter(|&q| !shielded(g, q)).collect();
    if opps.is_empty() {
        opps = g.opps(p).collect(); // combat damage to a protected player is prevented
    }
    if g.player(p).key == crate::impls::garland::KEY {
        opps = crate::impls::garland::attack_targets(g, p, opps); // never the monarch: the hit would end the steals
    }
    let able: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            g.is_creature(m) && !x.tapped && !x.noatk && !x.sick
        })
        .collect();
    // --- c3: infect damage is poison, not life; a tax or cap on q cuts what can be sent there
    let pows: Vec<i32> =
        able.iter().map(|&m| if crate::engine::combat::kw(g, m, "infect") { 0 } else { epow(g, m) }).collect();
    let key = g.player(p).key;
    let aggr = style(g, key).aggression;
    let mut items: Vec<(f64, PlayerId)> = vec![];
    for &q in &opps {
        let mut u = 0.25 * threat(g, p, q);
        if crate::impls::t6_plans::is_t6(g, p) {
            u += 0.25 * super::t6_table::threat_bonus(g, q); // Tier 6: hit whoever is about to win
        }
        let my = crate::engine::combat::sendable_power(g, p, q, &pows);
        let pshare = crate::engine::combat::poison_share(g, q, &able);
        if my as f64 >= g.player(q).life as f64 * 0.8 || pshare >= 0.8 {
            u += 4.0 + 2.0 * aggr; // go for the kill (ten poison counters are as lethal as the life)
        } else {
            u += 2.0 * pshare; // --- c3: and infect hits go where they bring a player nearer ten counters
        }
        u += 0.15 * g.player(p).grudge.get(&g.player(q).key).copied().unwrap_or(0.0); // hit back whoever hit you
        if !is_main(hand_key(g, p)) {
            u += pool::ninja_defender_bonus(g, p, q);
        }
        u += crate::impls::newcards_b::stagger_bonus(g, p, q); // Lightning, Army of One
        // planeswalkers about to ultimate draw attacks
        u += g
            .player(q)
            .perms
            .iter()
            .filter_map(|&m| {
                let x = g.perm(m);
                let pw = crate::engine::values::ptypes(g, m).has(Types::PLANESWALKER);
                if !pw || x.loyalty.unwrap_or(0) == 0 {
                    return None;
                }
                let up = crate::cardcode::ult_pressure(g, m);
                (up >= 0.6).then(|| 3.0 * up.min(1.0))
            })
            .psum();
        if has(g, q, Tag::Tergrid) {
            u += TERGRID_ATTACK; // Tergrid, God of Fright keeps every edict and discard: the table races it
        }
        let blockers = g.player(q).perms.iter().filter(|&&m| g.is_creature(m) && !g.perm(m).tapped).count();
        u -= 0.15 * blockers as f64 * (1.0 - aggr);
        if !g.hooks.is_empty() {
            // attack taxes and caps on q
            let (tax, cap) = crate::engine::combat::attack_restrictions(g, p, q);
            u -= 1.2 * tax as f64 + if cap.is_some_and(|c| c <= 2) { 1.5 } else { 0.0 };
        }
        items.push((u, q));
    }
    let t = temp(g, p);
    let d = sample(&mut g.rng, &items, t).unwrap();
    let ex: Vec<(f64, String)> = items.iter().map(|(u, q)| (*u, g.player(*q).name.to_string())).collect();
    let dn = g.player(d).name;
    explain(g, p, &ex, dn, "attacks");
    d
}

/// brain.filter_attackers: keep some ground creatures home when the table threatens a lot of damage
pub fn filter_attackers(g: &mut Game, p: PlayerId, atk: Vec<PermId>) -> Vec<PermId> {
    let s = Situation::new(g, p);
    let st = style(g, g.player(p).key);
    if s.danger < 0.25 {
        return atk;
    }
    let keep_p = sig((s.danger * st.caution - 0.35 * st.aggression - 0.15) / 0.12);
    let naj = g.player(p).key == "najeela";
    let mon = crate::impls::marchesa::monument_live(g, p); // Eldrazi Monument: its creatures fly (fliers always attack)
    let mut out = vec![];
    for &m in &atk {
        let x = g.perm(m);
        if x.fly
            || x.vig
            || x.army
            || (x.token && naj)
            || crate::impls::marchesa::doomed(g, m)
            || (mon && crate::dsl::has_kw(g, m, "flying"))
        {
            out.push(m); // (a Tombspawn dies at its end step anyway: no RNG draw is made for it)
            continue;
        }
        let f = 0.5 + 0.5 * (etgh(g, m) as f64 / 4.0).min(1.0);
        if g.rng.random() < keep_p * f {
            continue;
        }
        out.push(m);
    }
    if out.len() < atk.len() {
        crate::glog!(g, "      [{} keeps {} creature(s) home as blockers]", g.player(p).name, atk.len() - out.len());
    }
    out
}

// ------------------------------------------------------------------ end-of-turn window
/// brain._overload_rift: Cyclonic Rift at the end of the turn before yours: mana untaps next, so the overload costs
/// nothing extra. When it bounces clearly more than the best single target (1.5 times), drop the single-target
/// choices and rank the overload above them.
fn overload_rift(g: &Game, p: PlayerId, opts: Vec<Opt>) -> Vec<Opt> {
    let Some(rift) = g.player(p).hand.iter().copied().find(|&c| {
        let d = g.db.get(c);
        d.tags.str(Tag::Wipe) == Some("rift") && d.instant
    }) else {
        return opts;
    };
    let rname = g.db.get(rift).name.to_string();
    let Some(over) = opts.iter().find(|o| o.label == rname).cloned() else { return opts };
    let ol = decks::wipe_eval(g, p, "rift").0;
    let best = g
        .opps(p)
        .flat_map(|q| g.player(q).perms.iter().copied())
        .filter(|&m| !g.perm(m).phased)
        .map(|m| pval(g, m) * if g.perm(m).token { 1.0 } else { 0.5 })
        .fold(0.0, f64::max);
    if ol < 1.5 * best {
        return opts;
    }
    let pre = format!("{rname} -> ");
    let top = opts
        .iter()
        .filter(|o| o.label.starts_with(&pre))
        .map(|o| o.utility)
        .chain(std::iter::once(over.utility))
        .fold(f64::NEG_INFINITY, f64::max);
    let mut out: Vec<Opt> = opts.into_iter().filter(|o| !o.label.starts_with(&pre) && o.label != rname).collect();
    out.push(Opt { utility: top + 0.5, label: format!("{} (overload)", over.label), act: over.act });
    out
}

/// brain.end_of_turn_window: at the end of the turn before yours, spend mana you held up but didn't need:
/// instant-speed draw, removal and token spells. Mana untaps next, so holding has no value.
pub fn end_of_turn_window(g: &mut Game, p: PlayerId) -> Res {
    crate::t6stats::eot_window(g, p);
    crate::engine::turn::erebos_draw(g, p)?;
    // --- ai-planner: the planner's instant tutor (or the instant ritual that pays for it) for a line ready next turn
    if super::planner::applies(g, p) {
        for _ in 0..3 {
            if g.over || !g.player(p).alive {
                return Ok(());
            }
            let Some((step, plan, why)) = super::planner::eot_play(g, p)? else { break };
            let lbl = super::planner::label(g, step);
            let seq = super::planner::describe(g, &plan);
            crate::glog!(g, "      [{} end of turn: {lbl} [plan: {seq}; {why}]]", g.player(p).name);
            if !super::planner::perform(g, p, step)? {
                super::planner::bump(g, p, "plan|eot_play_failed");
                break;
            }
            super::planner::bump(g, p, "plan|eot_played");
            g.player_mut(p).stat("eot_casts", 1);
        }
    }
    for _ in 0..6 {
        if g.over || !g.player(p).alive {
            return Ok(());
        }
        let s = Situation::new(g, p);
        let mut opts = vec![];
        let gand = has(g, p, Tag::Gandalf); // Gandalf: sorceries at instant speed
        for c in g.player(p).hand.clone() {
            let d = g.db.get(c);
            let t = &d.tags;
            let flashed = crate::engine::cast::grants_flash(g, p, c); // Borne, Trickster, Floodcaller, Quicksilver ...
            if !(d.instant || ((gand || flashed) && d.sorcery))
                || t.has(Tag::Prot)
                || t.has(Tag::Rem)
                || t.has(Tag::Wipe)
            {
                continue;
            }
            if special(g, c) {
                continue; // cast only through their deck-specific logic
            }
            if t.has(Tag::Ctr) {
                if t.has(Tag::Eotdraw) && can_pay_now(g, p, c) {
                    // Mystic Confluence: draw three
                    opts.push(Opt {
                        utility: 2.5,
                        label: format!("{} (draw three)", d.name),
                        act: Some(Action::Plan { f: confluence_draw, arg: c.0 as i64 }),
                    });
                }
                continue;
            }
            let cv = t.has(Tag::Convoke);
            let (cg, cp) = cost_of(g, p, c).parts();
            if !can_pay_price(g, p, c, cg, &cp, cv) || (g.cast_checks() && !castable(g, p, c, "hand")) {
                continue;
            }
            const EOT: [Tag; 8] =
                [Tag::Draw, Tag::Tokx, Tag::Treas, Tag::Gifts, Tag::Intuition, Tag::Seal, Tag::Adnaus, Tag::Top];
            if EOT.iter().any(|&k| t.has(k)) || d.sorcery {
                let mut u = card_utility(g, p, &s, c);
                if u.is_none() && !t.has(Tag::Tokx) {
                    continue; // the deck's AI said no (Ad Nauseam at low life)
                }
                if t.has(Tag::Tokx) {
                    u = Some(3.0 + total_mana_spell(g, p, c, cv) as f64 / 2.0);
                }
                opts.push(Opt {
                    utility: u.unwrap(),
                    label: d.name.to_string(),
                    act: Some(Action::Cast { card: c, zone: None }),
                });
            }
        }
        opts.extend(wipe_options(g, p, &s, true)); // Cyclonic Rift's overload at instant speed
        for c in g.player(p).hand.clone() {
            // flash creatures: in before the next turn's draws
            let d = g.db.get(c);
            if !((d.creature && d.tag(Tag::Flash))
                || (d.perm && !d.land && crate::engine::cast::grants_flash(g, p, c))
                || crate::impls::kr_weaponry::flash_eot(g, c)) // Galvanic Key
                || special(g, c)
                || !can_pay_now(g, p, c)
                || (g.cast_checks() && !castable(g, p, c, "hand"))
            {
                continue;
            }
            if let Some(u) = card_utility(g, p, &s, c) {
                opts.push(Opt {
                    utility: u + 1.0,
                    label: d.name.to_string(),
                    act: Some(Action::Cast { card: c, zone: None }),
                });
            }
        }
        opts.extend(extra_options(g, p, &s, true, gand));
        if g.dsl_on {
            opts.extend(crate::dsl::ability_options(g, p, false)?);
        }
        opts.extend(hook_options(g, p, &s, None)?);
        opts.extend(decks::monolith_untap_options(g, p));
        let caution = style(g, g.player(p).key).caution;
        for mut o in removal_options(g, p, &s) {
            if let Some(Action::Removal { card, kick: 0, .. }) = &o.act
                && (g.db.get(*card).instant
                    || (g.db.get(*card).sorcery && (gand || crate::impls::karn_cards::liberator_flash(g, p, *card))))
            {
                o.utility += 1.2 * caution;
                opts.push(o);
            }
        }
        let mut opts = overload_rift(g, p, opts);
        super::rules::filter_options(g, p, &mut opts)?; // --- phase4-rules
        drop_refused_casts(g, p, &mut opts)?;
        if opts.is_empty() {
            return Ok(());
        }
        opts.push(Opt { utility: -1.5, label: "pass".into(), act: None });
        check_offers(g, p, &opts)?;
        let us: Vec<f64> = opts.iter().map(|o| o.utility).collect();
        let t = temp(g, p);
        let order = gumbel_order(&mut g.rng, &us, t);
        let mut done = false;
        for i in order {
            let Some(a) = &opts[i].act else { return Ok(()) };
            if act::perform(g, p, a)? {
                g.player_mut(p).stat("eot_casts", 1);
                let lbl = opts[i].label.clone();
                explain(g, p, &labels(&opts), &lbl, "end of turn");
                done = true;
                break;
            }
        }
        if !done {
            return Ok(());
        }
    }
    Ok(())
}

/// Mystic Confluence at the end of the turn before yours: its draw-three mode
fn confluence_draw(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let d = g.db.get(c);
    let n = d.tags.int_or_0(Tag::Eotdraw);
    let cost = cost_of(g, p, c);
    if !g.player(p).hand.contains(&c) || !can_pay_spell(g, p, c, &cost, false) {
        return Ok(false);
    }
    if !pay_spell(g, p, c, &cost, false)?.checked() {
        return Ok(false);
    }
    decks::remove_from_hand(g, p, c);
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c); // the card report counts a card as cast from this set
    let Some((who, _)) = crate::engine::stack::cast_window(g, p, c, "hand", Ctx::default(), 4.0, vec![])? else {
        return Ok(true);
    };
    g.player_mut(p).gy.push(c);
    draw(g, who, n as u32, false)?;
    Ok(true)
}

/// Settle the Wreckage held by the attacked d: cast on the attacking player p when the attackers are worth it or the
/// attack would be lethal. True if it was cast.
fn settle_response(g: &mut Game, d: PlayerId, p: PlayerId, atk: &[PermId]) -> Res<bool> {
    let held = g.player(d).hand.iter().copied().find(|&c| g.db.get(c).tags.str(Tag::Wipe) == Some("settle"));
    let Some(c) = held else { return Ok(false) };
    let (ol, _, victim) = decks::wipe_eval(g, d, "settle");
    if victim != Some(p) {
        return Ok(false);
    }
    // the attack it stops is worth something too
    let incoming: i32 = atk
        .iter()
        .filter(|&&m| g.perm(m).on_bf && g.perm(m).owner == p)
        .map(|&m| epow(g, m) * if double_strike(g, m) { 2 } else { 1 })
        .sum();
    let danger = Situation::new(g, d).danger;
    let lethal = incoming >= g.player(d).life;
    if !lethal && (ol + 0.5 * incoming as f64) / 2.2 - 2.5 + 2.0 * danger.min(1.5) <= 0.0 {
        return Ok(false);
    }
    crate::glog!(g, "  {} answers the attack: {}", g.player(d).name, g.db.get(c).name);
    if !cast_wipe(g, d, c, victim)? {
        return Ok(false);
    }
    g.player_mut(d).stat("attack_removal", 1);
    Ok(true)
}

/// Gandalf, Friend of the Shire, defend step: a wipe sorcery cast after attackers are declared when it kills more
/// opposing value (the attackers included) than ours and the attack would cost us a lot (a big share of our life, or
/// commander damage). Returns whether it was cast.
fn gandalf_wipe_response(g: &mut Game, d: PlayerId, p: PlayerId, atk: &[PermId]) -> Res<bool> {
    let incoming: i32 = atk
        .iter()
        .filter(|&&m| g.perm(m).on_bf && g.perm(m).owner == p)
        .map(|&m| epow(g, m) * if double_strike(g, m) { 2 } else { 1 })
        .sum();
    if incoming <= 0 || (incoming as f64) < g.player(d).life as f64 * 0.3 {
        return Ok(false); // the attack is no big deal
    }
    let s = Situation::new(g, d);
    let mut best: Option<(f64, CardId, Option<PlayerId>)> = None;
    for &c in &g.player(d).hand {
        let x = g.db.get(c);
        let Some(kind) = x.tags.str(Tag::Wipe) else { continue };
        if !x.sorcery {
            continue; // instants already have their own paths
        }
        let (cg, cp) = decks::wipe_cost(g, d, c).parts();
        if !can_pay_price(g, d, c, cg, &cp, false) {
            continue;
        }
        let (ol, ml, victim) = decks::wipe_eval(g, d, kind);
        // wipe_eval counts the attackers as board value; the attack we avoid is worth extra
        let swing = ol - 1.2 * ml + 0.5 * incoming as f64;
        if ol > ml && swing / 2.2 - 2.5 + 2.0 * s.danger.min(1.5) > 0.0 && best.is_none_or(|b| swing > b.0) {
            best = Some((swing, c, victim));
        }
    }
    let Some((_, c, victim)) = best else { return Ok(false) };
    crate::glog!(g, "  {} wipes the board after the attack: {}", g.player(d).name, g.db.get(c).name);
    if !cast_wipe(g, d, c, victim)? {
        return Ok(false);
    }
    g.player_mut(d).stat("attack_removal", 1);
    Ok(true)
}
