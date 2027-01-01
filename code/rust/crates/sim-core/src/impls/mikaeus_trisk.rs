//! The Mikaeus deck's combo-catalogue entries.
//!
//! **Mikaeus + Triskelion** (one of Sephiroth's old loops, impls/mine.rs `LOOPS[0]`, read
//! through `mine::loops_now` for any deck): Mikaeus, the Unhallowed returns every creature with a +1/+1 counter and
//! Triskelion pings its counters off, so it kills alone. It ran in the retired `ghave` deck's catalogue slice; Sheoldred
//! holds both pieces now, so the entry stays. The rest of that slice (Ghave's altar loops, the Finks and Nim lines) held
//! pieces no deck in the simulator plays and went with the key (2026-11-02).
//!
//! **Recurring Nightmare + Priest of Gix + Pawn of Ulamog + Ashnod's Altar** (JD's Rule 0 loop 3, the guide's name for
//! it). The Nightmare returns Priest of Gix (BBB) in place of a nontoken creature X; Pawn of Ulamog makes a Spawn when X
//! dies and Ashnod's Altar turns it into {C}{C}; the Nightmare is cast again ({2}{B}), returns X in place of Priest, and
//! the next pair starts. A pair makes 3 + 2 + 2 mana and costs 3 + 3, so it is one mana ahead: the loop runs as long as
//! the player likes only while that holds at today's prices (`loop_pays_for_itself`: a tax like Thalia's makes it finite,
//! and the line is not read), with Priest, X and the Nightmare all the player's own cards (a borrowed card goes to its
//! owner's graveyard or hand, where the next half could not use it), and with a death payoff out (or Gray Merchant of
//! Asphodel as the returned creature) it kills.
//!   - Played step by step the loop would spend 6-10 work ticks a pair for 30-60 pairs, so the AI plays it as a
//!     catalogue line: the first activation is real (`nightmare_loop_first`: the target is chosen before the costs, the
//!     opponents may answer the ability and the graveyard), then the recast (one Spawn into the Altar, the Nightmare
//!     cast through the counter window) and a removal window on Pawn, the Altar and Priest, and then the rest is
//!     abstract, as every catalogue line is.
//!   - The orientation: Priest in the graveyard and another nontoken creature on the battlefield (the first pair costs
//!     nothing), or Priest on the battlefield and a creature card in the graveyard (the first pair needs {B} from a land).
//!   - Pawn of Ulamog is deliberately NOT in `groups`: it would become a global combo piece by name and change counter
//!     priority and removal values for the three pool decks that play it. `ready` checks it instead (proposed limit
//!     M1-L5: the AI's tutors will not name Pawn as the missing piece of this line).

use crate::ai::plans::DRAIN_PAYOFFS;
use crate::engine::cast::castable;
use crate::engine::mana::{can_pay, can_pay_price, cost_of, pay_price};
use crate::engine::values::no_sac;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::combos::{Combo, Ready, Step, StepKind, done, loop_payoff, no_keys, no_src};
use crate::impls::line_check::{self as check, Takes};
use crate::impls::mikaeus_recursion::{NIGHTMARE, nightmare_activate, nightmare_can_activate, nightmare_fodder};
use crate::state::{Ctx, Game};
use crate::tag::Tag;

const MIKAEUS: &[&str] = &["Mikaeus, the Unhallowed"];
const TRISKELION: &[&str] = &["Triskelion"];
const SEPHIROTH: &str = "Sephiroth, Fabled SOLDIER // Sephiroth, One-Winged Angel";

const NOT_READY: fn() -> Ready = || (false, vec![], vec![]);

fn on_bf(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        x.on_bf
            && !x.phased
            && !x.neutered
            && x.cd.is_some_and(|c| &*g.db.get(c).name == name)
            && !crate::engine::values::stopped(g, &g.db.get(x.card()).name)
    })
}

/// a death payoff out (the catalogue's drain payoffs, or Sephiroth, Fabled SOLDIER's drain)
fn payoff(g: &Game, p: PlayerId) -> Option<PermId> {
    loop_payoff(g, p).or_else(|| on_bf(g, p, SEPHIROTH))
}

/// Sephiroth's loop 0 (impls/mine.rs `LOOPS[0]`) when it kills: alone, or with a death payoff out
fn mikaeus_trisk(g: &Game, p: PlayerId) -> Ready {
    let Some((_, keys, kills)) = super::mine::loops_now(g, p).into_iter().find(|x| x.0 == 0) else {
        return NOT_READY();
    };
    if !(kills || payoff(g, p).is_some()) || mikaeus_takes(g, p).is_empty() {
        return NOT_READY();
    }
    (true, keys, vec![])
}

fn mikaeus_takes(g: &Game, p: PlayerId) -> Takes {
    super::mine::loop_takes(g, p, 0)
}

/// the death drains take whom they can; Gray Merchant's enters drain takes each opponent
fn nightmare_takes(g: &Game, p: PlayerId) -> Takes {
    let mut takes = check::death_takes(g, p, false);
    let merchant = on_bf(g, p, GRAY_MERCHANT).is_some() || g.player(p).gy.iter().any(|&c| name_is(g, c, GRAY_MERCHANT));
    if merchant && check::enters_work(g, p, true) {
        takes = takes.and(check::drained(g, p, true));
    }
    takes
}

// ------------------------------------------------------------------ Recurring Nightmare + Priest of Gix + Pawn + Altar
const PRIEST: &str = "Priest of Gix";
const PAWN: &str = "Pawn of Ulamog";
const ALTAR: &str = "Ashnod's Altar";
const GRAY_MERCHANT: &str = "Gray Merchant of Asphodel";

/// mana a pair makes: Priest of Gix's {B}{B}{B} when it enters, and two sacrifices (X, then Priest), each of which Pawn
/// of Ulamog turns into a Spawn that Ashnod's Altar turns into {C}{C}
const LOOP_PRIEST_MANA: u32 = 3;
const LOOP_ALTAR_MANA: u32 = 2;
const LOOP_SACRIFICES_PER_PAIR: u32 = 2;
/// a pair casts the Nightmare once for each half
const LOOP_RECASTS_PER_PAIR: u32 = 2;

/// does a pair make at least as much mana as its recasts cost, at today's prices (a tax such as Thalia's makes the line
/// finite: it runs out of mana, not of pairs)? `nm` is the Nightmare on the battlefield.
fn loop_pays_for_itself(g: &Game, p: PlayerId, nm: PermId) -> bool {
    let cost = cost_of(g, p, g.perm(nm).card());
    let cost = (cost.total()) * LOOP_RECASTS_PER_PAIR;
    let each = crate::impls::line_check::death_yield(g, p, LOOP_ALTAR_MANA);
    LOOP_PRIEST_MANA + each * LOOP_SACRIFICES_PER_PAIR >= cost
}

/// which half of the loop starts it
enum Start {
    /// Priest of Gix in the graveyard, `x` on the battlefield: sacrifice x, return Priest
    PriestInGy(PermId),
    /// Priest of Gix on the battlefield, creature card x in the graveyard: sacrifice Priest, return x
    PriestOnBf(PermId, CardId),
}

fn name_is(g: &Game, c: CardId, n: &str) -> bool {
    &*g.db.get(c).name == n
}

/// the creature the first activation sacrifices when Priest is in the graveyard: another nontoken creature that is not
/// Pawn, Mikaeus or the commander, Gray Merchant first when there is no other payoff, else the cheapest
fn start_in_gy(g: &Game, p: PlayerId, payoff: bool) -> Option<PermId> {
    let cands: Vec<PermId> = nightmare_fodder(g, p)
        .into_iter()
        .filter(|&m| {
            let x = g.perm(m);
            !x.token
                && !x.is_cmd
                && x.orig == p // a borrowed creature goes to its owner's graveyard: this Nightmare could not return it
                && x.cd.is_some_and(|c| {
                    let d = g.db.get(c);
                    let drains = DRAIN_PAYOFFS.contains(&&*d.name) || d.tag(Tag::Bartist) || d.tag(Tag::Drain);
                    &*d.name != PAWN
                        && &*d.name != PRIEST
                        && !d.tag(Tag::Mikaeus)
                        && !(drains && &*d.name != GRAY_MERCHANT) // the payoff stays: it is what kills
                        && (payoff || &*d.name == GRAY_MERCHANT)
                })
        })
        .collect();
    cands.iter().copied().find(|&m| g.perm(m).cd.is_some_and(|c| name_is(g, c, GRAY_MERCHANT))).or_else(|| {
        cands
            .iter()
            .copied()
            .min_by(|&a, &b| crate::engine::values::pval(g, a).total_cmp(&crate::engine::values::pval(g, b)))
    })
}

/// the half the loop starts from now, when it is ready: Priest in the graveyard first (it costs nothing), else Priest on
/// the battlefield with {B} to spare for the first recast
fn start_of(g: &Game, p: PlayerId) -> Option<Start> {
    let payoff = loop_payoff(g, p).is_some();
    if g.player(p).gy.iter().any(|&c| name_is(g, c, PRIEST))
        && let Some(x) = start_in_gy(g, p, payoff)
    {
        return Some(Start::PriestInGy(x));
    }
    let priest = on_bf(g, p, PRIEST)?;
    // a borrowed Priest would be sacrificed into its owner's graveyard, where this Nightmare could not return it
    if g.perm(priest).is_cmd || g.perm(priest).orig != p || no_sac(g, priest) || !can_pay(g, p, 0, "B", false) {
        return None;
    }
    let cards: Vec<CardId> = g
        .player(p)
        .gy
        .iter()
        .copied()
        .filter(|&c| g.db.get(c).creature && !name_is(g, c, PRIEST) && !g.db.get(c).tag(Tag::Mikaeus))
        .filter(|&c| payoff || name_is(g, c, GRAY_MERCHANT))
        .collect();
    let x = cards
        .iter()
        .copied()
        .find(|&c| name_is(g, c, GRAY_MERCHANT))
        .or_else(|| cards.iter().copied().min_by_key(|&c| g.db.get(c).cmc))?;
    Some(Start::PriestOnBf(priest, x))
}

/// Rule 0 loop 3 when it kills: Recurring Nightmare, Pawn of Ulamog and Ashnod's Altar on the battlefield (the Nightmare
/// able to act), Priest of Gix and a second creature in place, and a death payoff out or Gray Merchant as the creature
fn nightmare_loop_ready(g: &Game, p: PlayerId) -> Ready {
    if super::mine::loops_blocked(g, p) {
        return NOT_READY();
    }
    // the Nightmare still in the hand is not ready: the ordinary cast deploys it and the line is read again
    let (Some(nm), Some(pawn), Some(altar)) = (on_bf(g, p, NIGHTMARE), on_bf(g, p, PAWN), on_bf(g, p, ALTAR)) else {
        return NOT_READY();
    };
    // the card goes back to its owner's hand each time, so it has to be p's own to be recast
    // (the last test: a Rule of Law style lock allows one spell a turn, so no second recast)
    if !nightmare_can_activate(g, p, nm)
        || g.perm(nm).orig != p
        || !check::mana_works(g, p, altar)
        // Priest of Gix's mana is its enters trigger
        || !check::enters_work(g, p, true)
        || nightmare_takes(g, p).is_empty()
        || !loop_pays_for_itself(g, p, nm)
        // (the Nightmare is cast again and again: Rule of Law allows one, Lavinia none above the land count)
        || !check::recasts(g, p, g.perm(nm).card(), "hand")
        || check::loop_tax(g, p, g.perm(nm).card(), false).is_none()
    {
        return NOT_READY();
    }
    if start_of(g, p).is_none() {
        return NOT_READY();
    }
    (true, vec![nm, pawn, altar], vec![])
}

/// step 1, for real: the first activation (target chosen before the costs). True if the target entered.
fn nightmare_loop_first(g: &mut Game, p: PlayerId) -> Res<bool> {
    let (Some(nm), Some(start)) = (on_bf(g, p, NIGHTMARE), start_of(g, p)) else { return Ok(false) };
    match start {
        Start::PriestInGy(x) => {
            let Some(t) = g.player(p).gy.iter().copied().find(|&c| name_is(g, c, PRIEST)) else { return Ok(false) };
            nightmare_activate(g, p, nm, t, x)
        }
        Start::PriestOnBf(priest, x) => nightmare_activate(g, p, nm, x, priest),
    }
}

/// step 2: one Spawn into the Altar for {C}{C}, then the Nightmare is cast again from the hand (a spell: the table may
/// counter it). False if it could not be paid or was countered.
fn nightmare_loop_recast(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(c) = g.player(p).hand.iter().copied().find(|&c| name_is(g, c, NIGHTMARE)) else { return Ok(false) };
    let (Some(altar), Some(spawn)) = (on_bf(g, p, ALTAR), spawn_of(g, p)) else { return Ok(false) };
    crate::impls::common::sac_through(g, p, altar, spawn)?;
    let (gn, pips) = cost_of(g, p, c).parts();
    if !castable(g, p, c, "hand") || !can_pay_price(g, p, c, gn, &pips, false) {
        return Ok(false);
    }
    let pay = |h: &mut Game| pay_price(h, p, c, gn, &pips, false);
    Ok(crate::engine::cast::cast_held(g, p, c, "hand", "hand", Ctx::default(), pay)?.resolved())
}

/// an Eldrazi Spawn token of p's (Pawn of Ulamog's)
fn spawn_of(g: &Game, p: PlayerId) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        x.token && x.on_bf && !x.phased && x.ttypes.contains(&"spawn")
    })
}

/// what the table may remove before the loop runs: Pawn, the Altar and Priest, as they stand now
fn nightmare_loop_keys(g: &Game, p: PlayerId) -> Vec<PermId> {
    [PAWN, ALTAR, PRIEST, NIGHTMARE].iter().filter_map(|n| on_bf(g, p, n)).collect()
}

static NIGHTMARE_LOOP_STEPS: [Step; 3] = [
    Step {
        label: "Recurring Nightmare: the first activation",
        kind: StepKind::Engine,
        src: no_src,
        pay: (0, ""),
        run: nightmare_loop_first,
        keys: no_keys,
        bill: crate::impls::combos::no_bill,
    },
    Step {
        label: "sacrifice a Spawn to Ashnod's Altar and cast Recurring Nightmare again",
        kind: StepKind::Spell,
        src: no_src,
        pay: (0, ""),
        run: nightmare_loop_recast,
        keys: no_keys,
        bill: crate::impls::combos::no_bill,
    },
    Step {
        label: "Recurring Nightmare, Pawn of Ulamog, Ashnod's Altar and Priest of Gix stay",
        kind: StepKind::Permanent,
        src: no_src,
        pay: (0, ""),
        run: done,
        keys: nightmare_loop_keys,
        bill: crate::impls::combos::no_bill,
    },
];

pub static COMBOS: [Combo; 2] = [
    Combo {
        name: "Mikaeus + Triskelion",
        groups: &[MIKAEUS, TRISKELION],
        ready: mikaeus_trisk,
        mana: (0, ""),
        finish: None,
        xcost: &[],
        steps: &[],
        takes: Some(mikaeus_takes),
    },
    Combo {
        name: "Recurring Nightmare + Priest of Gix + Pawn of Ulamog + Ashnod's Altar",
        groups: &[&["Recurring Nightmare"], &["Priest of Gix"], &["Ashnod's Altar"]],
        ready: nightmare_loop_ready,
        mana: (0, ""),
        finish: None,
        xcost: &[],
        steps: &NIGHTMARE_LOOP_STEPS,
        takes: Some(nightmare_takes),
    },
];
