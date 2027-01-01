//! Casual combos (brago): the unbounded-mana lines of `brago-azorius-blink-control` (Tier 2), which win through Agent
//! of Treachery blinked again and again until it has taken every permanent.
//!
//! - Peregrine Drake + Archaeomancer + Ghostly Flicker (its `Combo` entry stays in impls/t12_brago_meren.rs, which
//!   now uses `flicker_ready` and `FLICKER_STEPS` from here): Flicker blinks Drake and Archaeomancer, five lands
//!   untap and Flicker comes back to hand, two mana up each time (four or more lands: one up).
//! - Displacer Kitten + Archaeomancer + a mana enters creature + a flicker spell (new, `COMBOS`): cast Cloudshift
//!   ({W}) or Momentary Blink ({1}{W}) on Archaeomancer, Kitten's trigger blinks Peregrine Drake (five lands untap)
//!   or Cloud of Faeries (two), Archaeomancer returns the spell; Ghostly Flicker works as well (it blinks the mana
//!   creature with Archaeomancer, and Kitten blinks it again). Ephemerate is left out: cast from hand it is exiled
//!   (rebound), so Archaeomancer can't return it; Eerie Interlude returns its creatures only at the end step.
//!
//! Agent of Treachery is the finish: on the battlefield, in hand (cast with the loop's mana: nothing is paid for it
//! up front), or still in the library when a creature or artifact that draws as it enters (Mulldrifter, Cloudblazer,
//! Wall of Omens, Cryogen Relic) is on the battlefield: blinked with the loop, it draws the library down to the
//! Agent. The line has three answer windows: the flicker spell that starts it (counters), the Agent's cast (counters,
//! when it is cast), and each opponent's one try at instant-speed removal on a piece.

use crate::cards::Colors;
use crate::engine::cast::{cast_card, castable};
use crate::engine::mana::{Source, can_pay_price, cost_of, mana_units, pay_price};
use crate::engine::pool::Kind;
use crate::engine::reserve::Later;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::combos::{Combo, Ready, Step, StepKind, draws_freely, no_src, spell_bill};
use crate::impls::line_check::{self as check};
use crate::state::{Ctx, Game};

const AGENT: &str = "Agent of Treachery";
const ARCH: &str = "Archaeomancer";
const DRAKE: &str = "Peregrine Drake";
const FAERIES: &str = "Cloud of Faeries";
const KITTEN: &str = "Displacer Kitten";
const FLICKER: &str = "Ghostly Flicker";
const CLOUDSHIFT: &str = "Cloudshift";
const BLINK: &str = "Momentary Blink";
/// what draws as it enters, blinked with the loop to dig for Agent of Treachery
const DRAWERS: &[&str] = &["Mulldrifter", "Cloudblazer", "Wall of Omens", "Cryogen Relic"];

// ------------------------------------------------------------------ helpers
fn named(g: &Game, c: CardId, name: &str) -> bool {
    *g.db.get(c).name == *name
}

/// p's live permanent of this name (its own: a stolen one would go home when blinked)
fn mine(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        check::live(g, m) && x.owner == p && x.orig == p && x.cd.is_some_and(|c| named(g, c, name))
    })
}

fn held(g: &Game, p: PlayerId, name: &str) -> Option<CardId> {
    g.player(p).hand.iter().copied().find(|&c| named(g, c, name))
}

/// a spell in hand that p can cast now
fn castable_held(g: &Game, p: PlayerId, name: &str) -> Option<CardId> {
    held(g, p, name).filter(|&c| castable(g, p, c, "hand"))
}

/// how p gets Agent of Treachery: the permanent, the card in hand, or the library (dug for with a drawer)
enum Finish {
    Board(PermId),
    Hand(CardId),
    Library(CardId, PermId),
}

fn finish(g: &Game, p: PlayerId) -> Option<Finish> {
    if let Some(a) = mine(g, p, AGENT) {
        return Some(Finish::Board(a));
    }
    if let Some(c) = held(g, p, AGENT) {
        return castable(g, p, c, "hand").then_some(Finish::Hand(c));
    }
    let c = g.player(p).library.iter().copied().find(|&c| named(g, c, AGENT))?;
    // the Agent is drawn to: by an ability of the drawer's, into p's own hand
    let d = DRAWERS.iter().find_map(|n| mine(g, p, n)).filter(|&d| check::works(g, p, d))?;
    draws_freely(g, p).then_some(Finish::Library(c, d))
}

fn finish_keys(f: &Finish) -> Vec<PermId> {
    match *f {
        Finish::Board(a) => vec![a],
        Finish::Hand(_) => vec![],
        Finish::Library(_, d) => vec![d],
    }
}

/// the spell that starts the line: paid for and cast as any spell (it can be countered); true if it resolved
fn cast_start(g: &mut Game, p: PlayerId, c: CardId) -> Res<bool> {
    let cost = cost_of(g, p, c);
    if !g.player(p).hand.contains(&c) || !castable(g, p, c, "hand") || !can_pay_price(g, p, c, &cost, false) {
        return Ok(false);
    }
    g.combo_spell = true;
    let pay = |h: &mut Game| pay_price(h, p, c, &cost, false).map(|paid| paid.ok());
    let r = crate::engine::cast::cast_held(g, p, c, "hand", "hand", Ctx::default(), pay);
    g.combo_spell = false;
    Ok(r?.resolved())
}

/// the loop's mana pays for Agent of Treachery (dug out of the library first if need be); its cast can be countered
fn get_agent(g: &mut Game, p: PlayerId) -> Res<bool> {
    let c = match finish(g, p) {
        None => return Ok(false),
        Some(Finish::Board(_)) => return Ok(true),
        Some(Finish::Hand(c)) => c,
        Some(Finish::Library(c, d)) => {
            let lib = &mut g.player_mut(p).library;
            let Some(i) = lib.iter().position(|&x| x == c) else { return Ok(false) };
            lib.remove(i);
            g.player_mut(p).hand.push(c);
            crate::glog!(
                g,
                "    {} blinks {} again and again: draws down to {AGENT}",
                g.player(p).name,
                g.perm(d).name
            );
            c
        }
    };
    if !castable(g, p, c, "hand") {
        return Ok(false);
    }
    g.combo_spell = true;
    crate::engine::cast::put_mana_record(g, (g.db.get(c).cmc, true)); // the loop's mana pays for it
    let r = cast_card(g, p, c, "hand", Ctx::default());
    g.combo_spell = false;
    Ok(r? && mine(g, p, AGENT).is_some())
}

const AGENT_STEP: Step = Step {
    label: "cast Agent of Treachery with the loop's mana",
    kind: StepKind::Engine,
    src: no_src,
    pay: (0, ""),
    run: get_agent,
    keys: crate::impls::combos::no_keys,
    bill: crate::impls::combos::no_bill,
};

// ------------------------------------------------------------------ Peregrine Drake + Archaeomancer + Ghostly Flicker
/// Drake, Archaeomancer and four or more lands (Flicker costs three: four lands untapped is one mana up each time),
/// Ghostly Flicker castable in hand, and a way to Agent of Treachery
pub fn flicker_ready(g: &Game, p: PlayerId) -> Ready {
    let (Some(d), Some(a)) = (mine(g, p, DRAKE), mine(g, p, ARCH)) else { return (false, vec![], vec![]) };
    let Some(f) = castable_held(g, p, FLICKER).filter(|_| !crate::engine::repl::contained(g)) else {
        return (false, vec![], vec![]);
    };
    // Archaeomancer's trigger returns the Flicker, cast again and again
    // (each round untaps five lands at most and Flicker takes three: what is over pays a tax on it)
    let made = check::land_yield(g, p, 5);
    let spare = made.saturating_sub(4);
    let again = check::graveyard_works(g, p)
        && check::recasts(g, p, f, "hand")
        && check::loop_tax(g, p, f, false).is_some_and(|t| t <= spare);
    if made < 4 || !again || !check::enters_work(g, p, true) {
        return (false, vec![], vec![]);
    }
    let Some(fin) = finish(g, p) else { return (false, vec![], vec![]) };
    let mut keys = finish_keys(&fin);
    keys.extend([d, a]);
    (true, keys, vec![f])
}

fn flicker_cast(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(f) = held(g, p, FLICKER) else { return Ok(false) };
    cast_start(g, p, f)
}

fn flicker_keys(g: &Game, p: PlayerId) -> Vec<PermId> {
    [DRAKE, ARCH, AGENT].iter().filter_map(|n| mine(g, p, n)).collect()
}

pub const FLICKER_STEPS: &[Step] = &[
    Step {
        label: "Ghostly Flicker on Peregrine Drake and Archaeomancer",
        kind: StepKind::Spell,
        src: no_src,
        pay: (0, ""),
        run: flicker_cast,
        keys: crate::impls::combos::no_keys,
        bill: bill_flicker,
    },
    AGENT_STEP,
    Step {
        label: "the loop: blink Agent of Treachery until it has every permanent",
        kind: StepKind::Permanent,
        src: no_src,
        pay: (0, ""),
        run: crate::impls::combos::done,
        keys: flicker_keys,
        bill: crate::impls::combos::no_bill,
    },
];

// ------------------------------------------------------------------ Displacer Kitten + Archaeomancer
/// the mana creature Kitten blinks and the flicker spell to loop, best first: Peregrine Drake with any of the three
/// spells (a land up at two lands with Cloudshift), Cloud of Faeries with Cloudshift (one up). Kitten's trigger
/// resolves first and blinks the mana creature, so a Ghostly Flicker aimed at it too finds a new object: it untaps once
/// per loop like the others (Cloud of Faeries with Flicker loses one)
fn kitten_pick(g: &Game, p: PlayerId) -> Option<(PermId, CardId)> {
    let mut best: Option<(i32, PermId, CardId)> = None;
    for (mana_name, lands) in [(DRAKE, 5), (FAERIES, 2)] {
        let Some(m) = mine(g, p, mana_name) else { continue };
        let untap = check::land_yield(g, p, lands);
        for spell in [CLOUDSHIFT, BLINK, FLICKER] {
            let Some(c) = castable_held(g, p, spell) else { continue };
            let cost = cost_of(g, p, c);
            let cost = (cost.generic() as usize + cost.pips().len()) as i32;
            let net = untap as i32 - cost;
            if net > 0 && best.is_none_or(|b| net > b.0) {
                best = Some((net, m, c));
            }
        }
    }
    best.map(|b| (b.1, b.2))
}

fn kitten_ready(g: &Game, p: PlayerId) -> Ready {
    let (Some(k), Some(a)) = (mine(g, p, KITTEN), mine(g, p, ARCH)) else { return (false, vec![], vec![]) };
    let Some((m, c)) = kitten_pick(g, p).filter(|_| !crate::engine::repl::contained(g)) else {
        return (false, vec![], vec![]);
    };
    // (Archaeomancer takes the flicker spell back from the graveyard)
    if !check::graveyard_works(g, p)
        || !check::recasts(g, p, c, "hand")
        || check::loop_tax(g, p, c, false).is_none() // (`kitten_pick` priced it)
        || !check::enters_work(g, p, true)
    {
        return (false, vec![], vec![]);
    }
    let Some(fin) = finish(g, p) else { return (false, vec![], vec![]) };
    let mut keys = finish_keys(&fin);
    keys.extend([k, a, m]);
    (true, keys, vec![c])
}

fn kitten_cast(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some((_, c)) = kitten_pick(g, p) else { return Ok(false) };
    cast_start(g, p, c)
}

fn kitten_keys(g: &Game, p: PlayerId) -> Vec<PermId> {
    [KITTEN, ARCH, DRAKE, FAERIES, AGENT].iter().filter_map(|n| mine(g, p, n)).collect()
}

const KITTEN_STEPS: &[Step] = &[
    Step {
        label: "a flicker spell on Archaeomancer (Displacer Kitten blinks the mana creature)",
        kind: StepKind::Spell,
        src: no_src,
        pay: (0, ""),
        run: kitten_cast,
        keys: crate::impls::combos::no_keys,
        bill: bill_kitten,
    },
    AGENT_STEP,
    Step {
        label: "the loop: Kitten blinks Agent of Treachery until it has every permanent",
        kind: StepKind::Permanent,
        src: no_src,
        pay: (0, ""),
        run: crate::impls::combos::done,
        keys: kitten_keys,
        bill: crate::impls::combos::no_bill,
    },
];

/// the mana a loop that untaps p's lands again and again adds: far more than any turn can use
const LOOP_MANA: u32 = 60;

/// Treasures, Food, Clues and Blood are kept as counts, but they are permanents: the Agent takes them like any other (not
/// those of a player whose permanents are phased out: Teferi's Protection)
fn take_token_artifacts(g: &mut Game, p: PlayerId, opps: &[PlayerId]) {
    for &q in opps {
        let x = g.player(q);
        let got = (x.treasures, x.tapped_treasures, x.clues, x.foods, x.bloods);
        if (x.ring_prot && x.life_locked) || got == (0, 0, 0, 0, 0) {
            continue;
        }
        crate::engine::control::steal_token_artifacts(g, p, q);
        crate::glog!(
            g,
            "    {} takes {}'s Treasures ({}), Clues ({}), Food ({}) and Blood ({})",
            g.player(p).name,
            g.player(q).name,
            got.0,
            got.2,
            got.3,
            got.4
        );
    }
}

/// The loop blinks Agent of Treachery again and again: p takes every opposing permanent the Agent can legally target and,
/// since the mana creature untaps the lands each time, has any amount of the mana they make. Nobody is out of the game for
/// it: the game goes on.
pub(crate) fn steal_finish(g: &mut Game, p: PlayerId) -> Res {
    let Some(agent) = mine(g, p, AGENT) else { return Ok(()) };
    let opps: Vec<PlayerId> = g.opps(p).collect();
    // a shortcut: each opponent may answer it first (Teferi's Protection phases their permanents out)
    for &q in &opps {
        if !crate::engine::zones::loop_window(g, p, q)? {
            return Ok(());
        }
    }
    if !check::live(g, agent) || g.perm(agent).owner != p {
        return Ok(()); // answered in the window
    }
    let lands = g.player(p).lands.clone();
    for &l in &lands {
        g.perm_mut(l).tapped = false;
    }
    let colours = mana_units(g, p, false)
        .iter()
        .filter(|u| matches!(u.src, Source::Land(_)))
        .fold(Colors::NONE, |c, u| c.union(u.cols));
    for (colour, kind) in [('W', Kind::W), ('U', Kind::U), ('B', Kind::B), ('R', Kind::R), ('G', Kind::G)] {
        if colours.has(colour) {
            g.player_mut(p).mana.add(kind, LOOP_MANA);
        }
    }
    g.player_mut(p).mana.add(Kind::C, LOOP_MANA);
    crate::glog!(g, "    {} has unlimited mana", g.player(p).name);
    take_token_artifacts(g, p, &opps);
    // each blink is a new enters trigger with its own target (ward is paid from the loop's mana). A permanent that
    // makes others harder to take (the ward or hexproof it gives them) is taken first
    let mut tried: Vec<PermId> = vec![];
    while check::enters_work(g, p, true) {
        let left: Vec<PermId> = opps
            .iter()
            .flat_map(|&q| g.player(q).perms.iter().chain(&g.player(q).lands).copied())
            .filter(|m| !tried.contains(m) && !g.player(p).perms.contains(m) && !g.player(p).lands.contains(m))
            .collect();
        let legal = |g: &Game, m: PermId| crate::engine::choice::perm_legal(g, p, Some(agent), m, &|_, _| true);
        let cands: Vec<PermId> = left.iter().copied().filter(|&m| legal(g, m)).collect();
        let Some(&first) = cands.first() else { break };
        let hard: Vec<PermId> =
            left.iter().copied().filter(|&m| !legal(g, m) || crate::engine::ward::has_ward(g, m)).collect();
        let mut best = (0, first);
        if !hard.is_empty() {
            for &c in &cands {
                let was = g.perm(c).phased;
                g.perm_mut(c).phased = true; // the board without it
                let eases =
                    hard.iter().filter(|&&m| m != c && legal(g, m) && !crate::engine::ward::has_ward(g, m)).count();
                g.perm_mut(c).phased = was;
                if eases > best.0 {
                    best = (eases, c);
                }
            }
        }
        tried.push(best.1);
        crate::engine::control::steal(g, p, best.1, crate::engine::control::Duration::Permanent)?;
        if g.over {
            return Ok(());
        }
    }
    crate::engine::life::check_state(g)
}

pub static COMBOS: [Combo; 1] = [Combo {
    name: "Displacer Kitten + Archaeomancer + Peregrine Drake or Cloud of Faeries + a flicker spell (+ Agent of Treachery)",
    groups: &[&[KITTEN], &[ARCH], &[DRAKE, FAERIES], &[CLOUDSHIFT, BLINK, FLICKER], &[AGENT]],
    ready: kitten_ready,
    mana: (0, ""),
    finish: Some(steal_finish),
    xcost: &[],
    steps: KITTEN_STEPS,
    takes: None,
}];

// what each step's casts will cost (`Step::bill`)
fn bill_kitten(g: &Game, p: PlayerId) -> Vec<Later> {
    spell_bill(g, p, kitten_pick(g, p).map(|x| x.1))
}

fn bill_flicker(g: &Game, p: PlayerId) -> Vec<Later> {
    spell_bill(g, p, held(g, p, FLICKER))
}
