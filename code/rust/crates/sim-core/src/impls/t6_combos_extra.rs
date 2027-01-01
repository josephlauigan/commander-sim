//! Tier 6 combo lines, part 3 (plan row 18): the declared steps of two base combos, the cEDH lines the specs name that
//! were missing, and the Godo leftovers combo1 did not build. Framework: `combos::Combo` / `combos::Step` (each step
//! has the answer window that fits it; an answered step stops the combo, the pieces already played stay).
//!
//! * Base combos with steps (their `Combo` entries in `combos::BASE` point at `ORACLE_STEPS` / `KINNAN_BASALT_STEPS`):
//!   Thassa's Oracle + Demonic Consultation / Tainted Pact (cast Oracle, cast the exile spell in response, the
//!   Oracle trigger is a trigger window), Kinnan + Basalt Monolith (the loop's pieces must survive, then the outlet).
//! * Kinnan + Basalt with Thrasios and a reachable Finale; the Mirage Mirror shortcut is disabled until its
//!   colored mana and payoff are verified.
//! * Underworld Breach + Lion's Eye Diamond + Brain Freeze: the loop is played (real escapes, real storm mills, each
//!   cast counterable), finishing with an escaped Thassa's Oracle on an empty library or Brain Freeze on the table.
//! * Ad Nauseam: a real Ad Nauseam, then whichever line the cards drawn made ready (it needs the mana left).
//! * Hullbreaker Horror with Kinnan and two rocks that cast between each other (Mox Amber / Lotus Petal ...).
//! * Godo: Goblin Welder + Goblin Engineer, the rebuild with Godo already out (Cursed Mirror / Sculpting Steel / Jaxis /
//!   a token copy spell), and Basalt Monolith with a copied opposing Kinnan.

use super::combos::{
    self, Combo, QUIET, Ready, Step, StepKind, casts_in_a_row, done, no_keys, no_src, spell_bill, stopped_once_out,
};
use super::line_check::{self as check, Takes, TakesFn};
use super::t6_combos_godo as gd;
use super::t6_combos_godo::{Mana, affordable, bf, cost, in_hand, in_lib, nm, ok_ready};
use super::t6_godo::welder_go;
use crate::cards::Colors;
use crate::engine::cast::{cast_card, castable};
use crate::engine::mana::{can_pay, can_pay_price, cost_of, pay, pay_price};
use crate::engine::pool::Kind;
use crate::engine::reserve::Later;
use crate::engine::zones::die;
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, Game};
use crate::tag::Tag;

const ORACLE: &str = "Thassa's Oracle";
const CONSULT: &str = "Demonic Consultation";
const PACT: &str = "Tainted Pact";
const KINNAN: &str = "Kinnan, Bonder Prodigy";
const BASALT: &str = "Basalt Monolith";
const THRASIOS: &str = "Thrasios, Triton Hero";
const MIRAGE: &str = "Mirage Mirror";
const BREACH: &str = "Underworld Breach";
const LED: &str = "Lion's Eye Diamond";
const BRAIN_FREEZE: &str = "Brain Freeze";
const AD: &str = "Ad Nauseam";
const HORROR: &str = "Hullbreaker Horror";
const WELDER: &str = "Goblin Welder";
const ENGINEER: &str = "Goblin Engineer";
const SHIMMER: &str = "Heat Shimmer";

// ------------------------------------------------------------------ helpers
fn no() -> Ready {
    (false, vec![], vec![])
}

use super::line_check::live;

fn cname(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

fn in_gy(g: &Game, p: PlayerId, name: &str) -> Option<CardId> {
    g.player(p).gy.iter().copied().find(|&c| cname(g, c) == name)
}

fn in_hand_or_lib(g: &Game, p: PlayerId, name: &str) -> bool {
    in_hand(g, p, name).is_some() || in_lib(g, p, name)
}

/// pay for a card of this name in hand and cast it (the normal counter window); false if it can't be cast or was
/// countered
fn cast_hand(g: &mut Game, p: PlayerId, name: &str) -> Res<bool> {
    let Some(c) = in_hand(g, p, name) else { return Ok(false) };
    if !castable(g, p, c, "hand") {
        return Ok(false);
    }
    let price = cost_of(g, p, c);
    if !can_pay_price(g, p, c, &price, false) {
        return Ok(false);
    }
    let pay = |h: &mut Game| pay_price(h, p, c, &price, false).map(|paid| paid.ok());
    Ok(crate::engine::cast::cast_held(g, p, c, "hand", "hand", Ctx::default(), pay)?.resolved())
}

/// `cast_hand` for a card of one of these names in the graveyard that has flashback until end of turn (Snapcaster Mage):
/// paid at its mana cost, cast from the graveyard (exiled after)
fn cast_marked(g: &mut Game, p: PlayerId, names: &[&str]) -> Res<bool> {
    let Some(c) = crate::impls::snapcaster::marked(g, p).into_iter().find(|&c| names.contains(&&*g.db.get(c).name))
    else {
        return Ok(false);
    };
    if !castable(g, p, c, "gy") {
        return Ok(false);
    }
    let price = cost_of(g, p, c);
    if !can_pay_price(g, p, c, &price, false) {
        return Ok(false);
    }
    let pay = |h: &mut Game| pay_price(h, p, c, &price, false).map(|paid| paid.ok());
    Ok(crate::engine::cast::cast_held(g, p, c, "gy", "gy", Ctx::default(), pay)?.resolved())
}

/// a step that casts this card unless it is already on the battlefield
fn cast_unless_out(g: &mut Game, p: PlayerId, name: &str) -> Res<bool> {
    if bf(g, p, name).is_some() {
        return Ok(true);
    }
    Ok(cast_hand(g, p, name)? && bf(g, p, name).is_some())
}

const fn step(label: &'static str, kind: StepKind, run: fn(&mut Game, PlayerId) -> Res<bool>) -> Step {
    Step { label, kind, src: no_src, pay: (0, ""), run, keys: no_keys, bill: crate::impls::combos::no_bill }
}

const fn trig(
    label: &'static str,
    kind: StepKind,
    src: fn(&Game, PlayerId) -> Option<PermId>,
    run: fn(&mut Game, PlayerId) -> Res<bool>,
) -> Step {
    Step { label, kind, src, pay: (0, ""), run, keys: no_keys, bill: crate::impls::combos::no_bill }
}

const fn held(label: &'static str, keys: fn(&Game, PlayerId) -> Vec<PermId>) -> Step {
    Step {
        label,
        kind: StepKind::Permanent,
        src: no_src,
        pay: (0, ""),
        run: done,
        keys,
        bill: crate::impls::combos::no_bill,
    }
}

const fn combo(
    name: &'static str,
    groups: &'static [&'static [&'static str]],
    ready: fn(&Game, PlayerId) -> Ready,
    steps: &'static [Step],
    takes: TakesFn,
) -> Combo {
    Combo { name, groups, ready, mana: (0, ""), finish: None, xcost: &[], steps, takes: Some(takes) }
}

fn oracle_src(g: &Game, p: PlayerId) -> Option<PermId> {
    bf(g, p, ORACLE)
}

fn kinnan_src(g: &Game, p: PlayerId) -> Option<PermId> {
    bf(g, p, KINNAN)
}

fn horror_src(g: &Game, p: PlayerId) -> Option<PermId> {
    bf(g, p, HORROR)
}

fn win_alt(g: &mut Game, p: PlayerId) -> Res {
    crate::ai::win(g, p, "combo", Some(false))
}

// ================================================================== Thassa's Oracle + Consultation / Pact
fn cast_oracle(g: &mut Game, p: PlayerId) -> Res<bool> {
    g.combo_spell = true; // its own enter effect waits: the exile spell comes next
    let r = cast_hand(g, p, ORACLE);
    g.combo_spell = false;
    Ok(r? && bf(g, p, ORACLE).is_some())
}

/// Demonic Consultation (naming a card not in the library) or Tainted Pact (taking nothing): the library is exiled
fn cast_exiler(g: &mut Game, p: PlayerId) -> Res<bool> {
    let name = if in_hand(g, p, CONSULT).is_some() { CONSULT } else { PACT };
    let cast =
        if in_hand(g, p, name).is_none() { cast_marked(g, p, &[CONSULT, PACT])? } else { cast_hand(g, p, name)? };
    if !cast {
        return Ok(false);
    }
    let lib = std::mem::take(&mut g.player_mut(p).library);
    g.player_mut(p).exile.extend(lib);
    crate::glog!(g, "    {} exiles its library", g.player(p).name);
    Ok(true)
}

fn oracle_first(g: &mut Game, p: PlayerId) -> Res<bool> {
    if check::instant_speed_ok(g, p) { cast_oracle(g, p) } else { cast_exiler(g, p) }
}

fn oracle_second(g: &mut Game, p: PlayerId) -> Res<bool> {
    if bf(g, p, ORACLE).is_some() { cast_exiler(g, p) } else { cast_oracle(g, p) }
}

pub const ORACLE_STEPS: [Step; 3] = [
    step("cast the first spell of the Oracle line", StepKind::Spell, oracle_first).billed(bill_oracle),
    step("cast the second spell of the Oracle line", StepKind::Spell, oracle_second),
    trig("Thassa's Oracle's trigger: X is at least the library size", StepKind::Trigger, oracle_src, done),
];

/// the Oracle trigger resolved with an empty library: an alternate win
pub fn oracle_finish(g: &mut Game, p: PlayerId) -> Res {
    win_alt(g, p)
}

// ================================================================== Kinnan + Basalt Monolith
fn kinnan_basalt_keys(g: &Game, p: PlayerId) -> Vec<PermId> {
    [bf(g, p, KINNAN), bf(g, p, BASALT)].into_iter().flatten().collect()
}

pub const KINNAN_BASALT_STEPS: [Step; 2] = [
    held("Kinnan and Basalt Monolith stay in play through the loop", kinnan_basalt_keys),
    trig("Kinnan's ability puts a creature onto the battlefield (the outlet)", StepKind::Ability, kinnan_src, done),
];

/// can p pay {U}{G} (what Kinnan's own ability needs besides the loop's colourless)?
pub fn can_pay_ug(g: &Game, p: PlayerId) -> bool {
    can_pay(g, p, 0, "UG", false)
}

// ------------------------------------------------------------------ the other outlets
fn finale_combat(g: &Game, p: PlayerId) -> bool {
    !finale_attack(g, p, true).is_empty()
}

/// Finale of Devastation with a large X: one hasty attack with every creature, the one it finds among them, against
/// each opponent's best blocks
fn finale_takes(g: &Game, p: PlayerId) -> Takes {
    finale_attack(g, p, false)
}

/// `any`: only whether it takes anyone (`combos::split_attack`)
fn finale_attack(g: &Game, p: PlayerId, any: bool) -> Takes {
    // (X is all the colourless mana the loop makes)
    const PUMP: i64 = 1000;
    let ready = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| live(g, m) && g.is_creature(m) && !g.perm(m).tapped && !crate::dsl::has_kw(g, m, "defender"));
    let pool = combos::attackers(g, p, ready, PUMP, false);
    // the creatures it could find, without those another one of them is no worse than in the attack
    let mut finds: Vec<combos::Attacker> = vec![];
    if check::search_ok(g, p) && !crate::engine::repl::contained(g) {
        for &c in g.player(p).library.iter().chain(&g.player(p).gy) {
            let d = g.db.get(c);
            if d.creature && !d.has_kw("defender") {
                let a = combos::Attacker::card(g, p, c, PUMP, false).capped(PUMP);
                if !finds.iter().any(|b| b.covers(&a)) {
                    finds.retain(|b| !a.covers(b));
                    finds.push(a);
                }
            }
        }
        finds.sort_by_key(|a| std::cmp::Reverse(a.rank()));
    }
    let takes = check::attacked(g, p, true);
    // (the mana loop puts nothing in: only the Finale's creature)
    let split = |found: Option<combos::Attacker>| {
        let mut takes = takes.clone();
        let pool = pool.iter().copied().chain(found).collect();
        combos::split_attack(g, p, &mut takes, pool, false, 1, any);
        takes
    };
    let mut best: Option<Takes> = None;
    for &a in &finds {
        let t = split(Some(a));
        let done = t.who.len() == takes.who.len() || any && !t.who.is_empty();
        if best.as_ref().is_none_or(|b| t.who.len() > b.who.len()) {
            best = Some(t);
        }
        if done {
            break;
        }
    }
    best.unwrap_or_else(|| split(None))
}

/// the Finale the outlet draws into, or has in hand, can still be cast this turn
fn finale_castable(g: &Game, p: PlayerId) -> bool {
    let mine = g.player(p).hand.iter().chain(&g.player(p).library);
    mine.copied()
        .find(|&c| cname(g, c) == "Finale of Devastation")
        .is_some_and(|c| casts_in_a_row(g, p, &[(c, "hand")]))
}

/// the outlet's line with everything but its attack: the pieces, when the rest is in order
fn outlet_pieces(g: &Game, p: PlayerId, outlet: &str) -> Option<Vec<PermId>> {
    let (k, b, o) = (bf(g, p, KINNAN)?, bf(g, p, BASALT)?, bf(g, p, outlet)?);
    // Only Thrasios into a reachable Finale is currently modeled with a verified payoff.
    // Reserve the startup mana and Finale's GG together; the loop makes colorless only.
    if outlet != THRASIOS
        || !check::works(g, p, o)
        || !check::works(g, p, b)
        || !check::mana_works(g, p, b)
        || !in_hand_or_lib(g, p, "Finale of Devastation")
        || !can_pay(g, p, if g.perm(b).tapped { 3 } else { 0 }, "GG", false)
        || !finale_castable(g, p)
    {
        return None;
    }
    Some(vec![k, b, o])
}

fn outlet_ready(g: &Game, p: PlayerId, outlet: &str) -> Ready {
    match outlet_pieces(g, p, outlet) {
        Some(keys) if finale_combat(g, p) => (true, keys, vec![]),
        _ => no(),
    }
}

/// the Thrasios line's readiness and whom it takes out, from one reading of the attack
pub(crate) fn thrasios_plan(g: &Game, p: PlayerId) -> Option<(Vec<PermId>, Vec<CardId>, Takes)> {
    let keys = outlet_pieces(g, p, THRASIOS)?;
    let takes = finale_takes(g, p);
    (!takes.is_empty()).then_some((keys, vec![], takes))
}

fn ready_thrasios(g: &Game, p: PlayerId) -> Ready {
    outlet_ready(g, p, THRASIOS)
}

fn ready_mirage(g: &Game, p: PlayerId) -> Ready {
    outlet_ready(g, p, MIRAGE)
}

fn thrasios_src(g: &Game, p: PlayerId) -> Option<PermId> {
    bf(g, p, THRASIOS)
}

fn mirage_src(g: &Game, p: PlayerId) -> Option<PermId> {
    bf(g, p, MIRAGE)
}

fn thrasios_keys(g: &Game, p: PlayerId) -> Vec<PermId> {
    [bf(g, p, KINNAN), bf(g, p, BASALT), bf(g, p, THRASIOS)].into_iter().flatten().collect()
}

fn mirage_keys(g: &Game, p: PlayerId) -> Vec<PermId> {
    [bf(g, p, KINNAN), bf(g, p, BASALT), bf(g, p, MIRAGE)].into_iter().flatten().collect()
}

fn basalt_start(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(b) = bf(g, p, BASALT) else { return Ok(false) };
    let startup = if g.perm(b).tapped { 3 } else { 0 };
    if !can_pay(g, p, startup, "GG", false) || !pay(g, p, startup, "GG", false)?.ok() {
        return Ok(false);
    }
    if startup > 0 {
        g.perm_mut(b).tapped = false;
    }
    Ok(true)
}

fn thrasios_finale(g: &mut Game, p: PlayerId) -> Res<bool> {
    let name = "Finale of Devastation";
    if in_hand(g, p, name).is_none() {
        let Some(i) = g.player(p).library.iter().position(|&c| cname(g, c) == name) else { return Ok(false) };
        let c = g.player_mut(p).library.remove(i);
        g.player_mut(p).hand.push(c);
    }
    let Some(c) = in_hand(g, p, name) else { return Ok(false) };
    Ok(super::t6_combos_t6::cast_abstract(g, p, c, true)? && finale_combat(g, p))
}

const THRASIOS_STEPS: [Step; 4] = [
    held("Kinnan, Basalt Monolith and Thrasios stay in play", thrasios_keys),
    step("start Basalt Monolith", StepKind::Engine, basalt_start).billed(bill_basalt),
    trig("Thrasios: {4}, scry and reveal, again and again (draw the deck)", StepKind::Ability, thrasios_src, done),
    step("cast Finale of Devastation", StepKind::Spell, thrasios_finale),
];

const MIRAGE_STEPS: [Step; 3] = [
    held("Kinnan, Basalt Monolith and Mirage Mirror stay in play", mirage_keys),
    trig(
        "Mirage Mirror copies a dual land, then Basalt Monolith: infinite {U}{G}",
        StepKind::Ability,
        mirage_src,
        done,
    ),
    trig("Kinnan's ability puts every creature onto the battlefield", StepKind::Ability, kinnan_src, done),
];

// ================================================================== Underworld Breach + LED + Brain Freeze
const LINE: [&str; 4] = [BREACH, LED, BRAIN_FREEZE, ORACLE];

/// cards in hand and graveyard that can pay an escape cost (not the line's own cards)
fn fuel(g: &Game, p: PlayerId) -> usize {
    let pl = g.player(p);
    pl.hand.iter().chain(pl.gy.iter()).filter(|&&c| !LINE.contains(&cname(g, c))).count()
}

fn gy_castable(g: &Game, p: PlayerId, name: &str) -> bool {
    in_gy(g, p, name).is_some_and(|c| castable(g, p, c, "gy"))
}

/// where the Brain Freeze is: in hand (LED discards it into the graveyard) or already in the graveyard
fn bf_available(g: &Game, p: PlayerId) -> bool {
    in_hand(g, p, BRAIN_FREEZE).is_some() || gy_castable(g, p, BRAIN_FREEZE)
}

fn oracle_available(g: &Game, p: PlayerId) -> bool {
    in_hand(g, p, ORACLE).is_some() || gy_castable(g, p, ORACLE)
}

fn breach_ready(g: &Game, p: PlayerId, with_oracle: bool) -> Ready {
    let breach = bf(g, p, BREACH).is_some()
        || in_hand(g, p, BREACH)
            .is_some_and(|c| castable(g, p, c, "hand") && crate::engine::mana::can_pay_cast(g, p, c, 1, "R"));
    let led = bf(g, p, LED).is_some() || in_hand(g, p, LED).is_some_and(|c| castable(g, p, c, "hand"));
    // (escape takes everything from the graveyard: Rest in Peace leaves it empty)
    if !breach || !led || !check::graveyard_works(g, p) {
        return no();
    }
    if !bf_available(g, p) || fuel(g, p) < 3 || oracle_available(g, p) != with_oracle {
        return no();
    }
    // the diamond's mana, and Brain Freeze and the diamond cast again and again
    let diamond = match bf(g, p, LED) {
        Some(m) => check::mana_works(g, p, m),
        None => !stopped_once_out(g, p, LED, false),
    };
    let freeze =
        in_hand(g, p, BRAIN_FREEZE).map(|c| (c, "hand")).or_else(|| in_gy(g, p, BRAIN_FREEZE).map(|c| (c, "gy")));
    let again = bf(g, p, LED).and_then(|m| g.perm(m).cd).or_else(|| in_hand(g, p, LED));
    let (Some(freeze), Some(again)) = (freeze, again) else { return no() };
    if !diamond || !casts_in_a_row(g, p, &[freeze, (again, "gy")]) {
        return no();
    }
    let takes = if with_oracle { breach_oracle_takes(g, p) } else { check::milled(g, p) };
    if takes.is_empty() {
        return no();
    }
    ok_ready()
}

/// the escaped Oracle wins through its enters trigger
fn breach_oracle_takes(g: &Game, p: PlayerId) -> Takes {
    if check::enters_work(g, p, true) { check::outright(g, p) } else { Takes::none() }
}

fn ready_breach_oracle(g: &Game, p: PlayerId) -> Ready {
    breach_ready(g, p, true)
}

/// the Brain Freeze copies that empty the library of everyone the table loop can take out (a copy mills three)
fn copies_needed(g: &Game, p: PlayerId) -> usize {
    check::milled(g, p).who.iter().map(|&q| g.player(q).library.len().div_ceil(3)).sum()
}

/// spells cast this turn, by anyone: the next Brain Freeze is copied once for each
fn storm(g: &Game) -> usize {
    g.players.iter().map(|q| crate::engine::cast::casts_this_turn(g, q.id).max(0) as usize).sum()
}

/// can `fuel` cards to exile pay for enough rounds to make `copies` copies? Each round escapes Lion's Eye Diamond and
/// Brain Freeze (three cards each) and makes a copy for each spell cast so far, the two of the round included
fn freezes_table(mut fuel: usize, mut storm: usize, mut copies: usize) -> bool {
    for _ in 0..12 {
        if copies == 0 || fuel < 6 {
            break;
        }
        fuel -= 6;
        storm += 2;
        copies = copies.saturating_sub(storm);
    }
    copies == 0
}

/// Whether the finite graveyard funds every escape of the table line: the real cast and mill sequence in numbers, without
/// copying the game or touching its random stream. A line that leaves an opponent in the game must also leave p a library
/// to draw from.
fn table_fueled(g: &Game, p: PlayerId) -> bool {
    let Some(mut fuel) = fuel(g, p).checked_sub(3) else { return false }; // the first Brain Freeze
    let mut lib = g.player(p).library.iter().rev();
    let mut left = g.player(p).library.len();
    let mut storm = storm(g) + usize::from(bf(g, p, BREACH).is_none()) + usize::from(bf(g, p, LED).is_none()) + 1;
    let copies = copies_needed(g, p);
    let mut mill = |storm: usize, fuel: &mut usize| {
        let n = left.min(3 * storm);
        *fuel += lib.by_ref().take(n).filter(|&&c| !LINE.contains(&cname(g, c))).count();
        left -= n;
        left
    };
    let mut after = mill(storm, &mut fuel);
    for _ in 0..10 {
        if freezes_table(fuel, storm, copies) || after == 0 || fuel < 6 {
            break;
        }
        fuel -= 6;
        storm += 2;
        after = mill(storm, &mut fuel);
    }
    freezes_table(fuel, storm, copies) && (after > 0 || check::milled(g, p).full(g, p))
}

fn ready_breach_table(g: &Game, p: PlayerId) -> Ready {
    // (the arithmetic only for a line that is otherwise ready)
    let ready = breach_ready(g, p, false);
    if ready.0 && table_fueled(g, p) { ready } else { no() }
}

/// escape a card of this name from the graveyard with Underworld Breach: exile three other cards (the line's own
/// cards last), then the real cast (counter window, effects); the mana comes from Lion's Eye Diamond
fn escape(g: &mut Game, p: PlayerId, name: &str, ctx: Ctx) -> Res<bool> {
    let Some(c) = in_gy(g, p, name) else { return Ok(false) };
    if !castable(g, p, c, "gy") {
        return Ok(false);
    }
    let mut others: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&x| x != c).collect();
    others.sort_by_key(|&x| LINE.contains(&cname(g, x)));
    if others.len() < 3 {
        return Ok(false);
    }
    for &x in others.iter().take(3) {
        let pl = g.player_mut(p);
        if let Some(i) = pl.gy.iter().position(|&y| y == x) {
            pl.gy.remove(i);
            pl.exile.push(x);
        }
    }
    crate::glog!(g, "  {} escapes {} with Underworld Breach", g.player(p).name, name);
    let mv = g.db.get(c).cmc;
    crate::engine::cast::put_mana_record(g, (mv, mv > 0)); // Lion's Eye Diamond's mana pays for it
    cast_card(g, p, c, "escape", ctx)
}

/// sacrifice Lion's Eye Diamond (a mana ability: nothing answers it): the hand is discarded, UUU is made
fn crack_led(g: &mut Game, p: PlayerId) -> Res {
    if let Some(m) = bf(g, p, LED) {
        die(g, m, "sac")?;
    }
    let hand = std::mem::take(&mut g.player_mut(p).hand);
    g.player_mut(p).gy.extend(hand);
    Ok(())
}

/// escape Lion's Eye Diamond again and crack it
fn led_round(g: &mut Game, p: PlayerId) -> Res<bool> {
    if !escape(g, p, LED, Ctx::default())? {
        return Ok(false);
    }
    crack_led(g, p)?;
    Ok(true)
}

fn brain_freeze_at(g: &mut Game, p: PlayerId, whom: Vec<PlayerId>) -> Res<bool> {
    escape(g, p, BRAIN_FREEZE, Ctx { mill: whom, ..Ctx::default() })
}

fn cast_breach(g: &mut Game, p: PlayerId) -> Res<bool> {
    cast_unless_out(g, p, BREACH)
}

fn cast_led(g: &mut Game, p: PlayerId) -> Res<bool> {
    cast_unless_out(g, p, LED)
}

fn breach_keys(g: &Game, p: PlayerId) -> Vec<PermId> {
    bf(g, p, BREACH).into_iter().collect()
}

/// crack LED, then the first Brain Freeze on yourself (storm: every copy mills three)
fn first_freeze(g: &mut Game, p: PlayerId) -> Res<bool> {
    crack_led(g, p)?;
    brain_freeze_at(g, p, vec![p; 200])
}

/// repeat LED, Brain Freeze at yourself until `done`
fn self_loop(g: &mut Game, p: PlayerId, done: impl Fn(&Game) -> bool) -> Res<bool> {
    for _ in 0..10 {
        if done(g) {
            return Ok(true);
        }
        if !led_round(g, p)? || !brain_freeze_at(g, p, vec![p; 200])? {
            return Ok(false);
        }
    }
    Ok(done(g))
}

/// until the library is empty (Oracle line)
fn self_loop_empty(g: &mut Game, p: PlayerId) -> Res<bool> {
    self_loop(g, p, |g| g.player(p).library.is_empty())
}

/// until the graveyard holds the fuel for the table (Brain Freeze line)
fn self_loop_fuel(g: &mut Game, p: PlayerId) -> Res<bool> {
    let fed = |g: &Game| freezes_table(fuel(g, p), storm(g), copies_needed(g, p));
    self_loop(g, p, |g| fed(g) || g.player(p).library.is_empty())?;
    Ok(fed(g))
}

/// escape Oracle on the empty library: its enter effect wins (a trigger the table can still answer)
fn escape_oracle(g: &mut Game, p: PlayerId) -> Res<bool> {
    if !led_round(g, p)? {
        return Ok(false);
    }
    Ok(escape(g, p, ORACLE, Ctx::default())? || g.over)
}

/// the Oracle's trigger resolved (the win ends the game); anything else means it was answered
fn oracle_won(g: &mut Game, _p: PlayerId) -> Res<bool> {
    Ok(g.over)
}

/// practice mode: the person's table shortcut for the Oracle line is assembled and will run through. Breach and Lion's Eye
/// Diamond are on the battlefield, Brain Freeze and Thassa's Oracle are in hand or castable from the graveyard, and the
/// graveyard can pay for the escapes: three other cards for the first Brain Freeze, and the first Brain Freeze
/// (it mills 3 x (spells cast before it this turn + 1)) must leave six more for the next two escapes. The mana is
/// Lion's Eye Diamond's own: each crack makes three more than the cast after it costs.
pub fn human_loop_ready(g: &Game, p: PlayerId) -> bool {
    let storm: i32 = g.players.iter().map(|q| crate::engine::cast::casts_this_turn(g, q.id)).sum();
    let f = fuel(g, p) as i32;
    bf(g, p, BREACH).is_some()
        && bf(g, p, LED).is_some()
        && bf_available(g, p)
        && oracle_available(g, p)
        && f >= 3
        && f + 3 * storm >= 6
}

/// practice mode: play the loop out (the same real escapes and storm mills as the AI's line, each one a cast the table
/// may answer): crack LED, Brain Freeze at yourself, again and again until the library is empty, then escape Thassa's
/// Oracle. True if the Oracle's trigger won the game.
pub fn human_loop(g: &mut Game, p: PlayerId) -> Res<bool> {
    crate::glog!(g, "  {} loops Underworld Breach + Lion's Eye Diamond + Brain Freeze", g.player(p).name);
    let r = first_freeze(g, p)? && self_loop_empty(g, p)? && escape_oracle(g, p)?;
    if !g.over {
        let n = g.player(p).library.len();
        crate::glog!(
            g,
            "    the loop stopped (it was answered or ran out of cards); library {n} card{}",
            if n == 1 { "" } else { "s" }
        );
    }
    Ok(r && g.over)
}

/// Brain Freeze on the table, round after round, until the library of everyone it can take out is empty
fn table_loop(g: &mut Game, p: PlayerId) -> Res<bool> {
    let libs = |g: &Game| -> Vec<(PlayerId, usize)> {
        check::milled(g, p).who.into_iter().map(|q| (q, g.player(q).library.len())).filter(|x| x.1 > 0).collect()
    };
    for _ in 0..12 {
        let left = libs(g);
        if left.is_empty() {
            return Ok(true);
        }
        if !led_round(g, p)? {
            return Ok(false);
        }
        let mut whom = vec![];
        for (q, n) in left {
            whom.extend(std::iter::repeat_n(q, n.div_ceil(3)));
        }
        if !brain_freeze_at(g, p, whom)? {
            return Ok(false);
        }
    }
    Ok(libs(g).is_empty())
}

/// the opponents' libraries are empty: they lose at their next draw
fn table_finish(g: &mut Game, p: PlayerId) -> Res {
    let takes = check::milled(g, p);
    crate::ai::win_over(g, p, &takes, "combo")
}

const BREACH_OPEN: [Step; 5] = [
    step("cast Underworld Breach", StepKind::Spell, cast_breach).billed(bill_breach),
    held("Underworld Breach stays in play (enchantment removal before the first escape)", breach_keys),
    step("cast Lion's Eye Diamond", StepKind::Spell, cast_led).billed(bill_led),
    step("crack Lion's Eye Diamond, escape Brain Freeze on yourself", StepKind::Spell, first_freeze),
    step(
        "Lion's Eye Diamond and Brain Freeze escape again until the library is empty",
        StepKind::Spell,
        self_loop_empty,
    ),
];

const BREACH_ORACLE_STEPS: [Step; 7] = [
    BREACH_OPEN[0],
    BREACH_OPEN[1],
    BREACH_OPEN[2],
    BREACH_OPEN[3],
    BREACH_OPEN[4],
    step("escape Lion's Eye Diamond and Thassa's Oracle", StepKind::Spell, escape_oracle),
    step("Thassa's Oracle's trigger on an empty library", StepKind::Engine, oracle_won),
];

const BREACH_TABLE_STEPS: [Step; 6] = [
    BREACH_OPEN[0],
    BREACH_OPEN[1],
    BREACH_OPEN[2],
    BREACH_OPEN[3],
    step("fuel the graveyard, then Brain Freeze at the table again and again", StepKind::Spell, self_loop_fuel),
    step("Brain Freeze mills every opponent's library", StepKind::Spell, table_loop),
];

// ================================================================== Ad Nauseam into a win
fn ad_ready(g: &Game, p: PlayerId) -> Ready {
    let Some(ad) = in_hand(g, p, AD) else { return no() };
    // the line found after it takes a second spell at least
    if g.player(p).life < 26
        || !castable(g, p, ad, "hand")
        || !check::recasts(g, p, ad, "hand")
        || ad_takes(g, p).is_empty()
    {
        return no();
    }
    let (oracle_line, breach_line) = (oracle_dig(g, p), breach_dig(g, p));
    if !(oracle_line || breach_line) {
        return no();
    }
    // --- t6-stops: Ad Nauseam is a dig, not a combo piece. "In hand or library" made every deck with the cards in it
    // "ready" the turn it held Ad Nauseam and the mana, and most of those attempts drew ten cards, paid sixteen life
    // and found nothing (traced: Kraum/Tymna with nothing of the line in hand, Rograkh/Silas with the Oracle gone).
    // Ready now means Ad Nauseam is likely to find what the line lacks, with the life it can spend.
    if crate::ai::t6_stops::on() && ad_odds(g, p, oracle_line, breach_line) < AD_MIN_ODDS {
        return no();
    }
    ok_ready()
}

/// whom the lines it digs for could take out
fn ad_takes(g: &Game, p: PlayerId) -> Takes {
    if in_hand_or_lib(g, p, ORACLE)
        && (in_hand_or_lib(g, p, CONSULT) || in_hand_or_lib(g, p, PACT))
        && check::enters_work(g, p, true)
    {
        return check::outright(g, p);
    }
    if in_hand_or_lib(g, p, BREACH)
        && in_hand_or_lib(g, p, LED)
        && in_hand_or_lib(g, p, BRAIN_FREEZE)
        && check::graveyard_works(g, p)
        && check::enters_work(g, p, true)
        && in_hand_or_lib(g, p, ORACLE)
    {
        return check::outright(g, p);
    }
    Takes::none()
}

/// the least chance Ad Nauseam must have of finding the line for it to be called ready
const AD_MIN_ODDS: f64 = 0.4;

/// the chance that Ad Nauseam finds the missing pieces of the better line it can still pay for: the cards it can
/// draw with the life above the table's threat floor (at most 15, as the dig is capped), taken from the library
fn ad_odds(g: &Game, p: PlayerId, oracle_line: bool, breach_line: bool) -> f64 {
    let lib = &g.player(p).library;
    let copies = |names: &[&str]| lib.iter().filter(|&&c| names.contains(&cname(g, c))).count();
    let held = |names: &[&str]| names.iter().any(|n| in_hand(g, p, n).is_some());
    let spend = g.player(p).life - crate::ai::plans::adnaus_floor(g, p) - 7;
    let d = ((spend.max(0) as f64 / crate::ai::plans::adnaus_life_per_card(g, p)) as usize).min(15);
    // the groups of a line still to find: the copies of each in the library
    let missing =
        |groups: &[&[&str]]| -> Vec<usize> { groups.iter().filter(|grp| !held(grp)).map(|grp| copies(grp)).collect() };
    let mut best = 0.0f64;
    if oracle_line {
        best = best.max(find_all(lib.len(), d, &missing(&[&[ORACLE], &[CONSULT, PACT]])));
    }
    if breach_line {
        best = best.max(find_all(lib.len(), d, &missing(&[&[BREACH], &[LED], &[BRAIN_FREEZE]])));
    }
    best
}

/// the chance that `d` cards drawn from `n` include at least one copy of every group, `ks[i]` being the copies of
/// group i among the `n` (inclusion and exclusion over the groups that are missed)
pub fn find_all(n: usize, d: usize, ks: &[usize]) -> f64 {
    let d = d.min(n); // a library of ten cannot give fifteen
    if ks.iter().any(|&k| k == 0) {
        return 0.0; // a piece is not in the library: the dig cannot find it
    }
    let mut total = 0.0;
    for mask in 0..(1u32 << ks.len()) {
        let sum: usize = ks.iter().enumerate().filter(|(i, _)| mask >> i & 1 == 1).map(|(_, &k)| k).sum();
        // the chance that none of the d cards is among those `sum` copies
        let miss =
            if n < sum + d { 0.0 } else { (0..d).map(|j| (n - sum - j) as f64 / (n - j) as f64).product::<f64>() };
        total += if mask.count_ones() % 2 == 0 { miss } else { -miss };
    }
    total.clamp(0.0, 1.0)
}

fn cast_ad(g: &mut Game, p: PlayerId) -> Res<bool> {
    cast_hand(g, p, AD)
}

/// the cards Ad Nauseam drew made a line ready (with the mana that is left): go for it
fn found_a_line(g: &mut Game, p: PlayerId) -> Res<bool> {
    for part in ["Thassa's Oracle + Demonic", "Underworld Breach + Lion's Eye Diamond + Brain Freeze (Thassa"] {
        if let Some(i) = combos::combo_index(part)
            && combos::ready(g, p, i)
        {
            if combos::attempt(g, p, i as i64)? {
                return Ok(true);
            }
        }
    }
    crate::glog!(g, "    Ad Nauseam found no line it can pay for");
    Ok(false)
}

const AD_STEPS: [Step; 2] = [
    step("cast Ad Nauseam", StepKind::Spell, cast_ad).billed(bill_ad),
    step("play the line the cards drawn made ready", StepKind::Engine, found_a_line).billed(bill_found),
];

/// the line found (if any) ran its own steps and finish; nothing more to do
fn ad_finish(_g: &mut Game, _p: PlayerId) -> Res {
    Ok(())
}

// ================================================================== Hullbreaker Horror + two rocks
/// rocks that make mana when cast between each other with the Horror out (the NBC primer's list)
const LOOP_A: &[&str] = &["Mox Opal", "Mox Amber", "Sol Ring", "Grim Monolith", "Mana Vault"];
const LOOP_B: &[&str] =
    &["Basalt Monolith", "Chrome Mox", "Lotus Petal", "Fellwar Stone", "Arcane Signet", "Talisman of Curiosity"];

fn loop_pair(a: &str, b: &str) -> bool {
    a != b
        && ((LOOP_A.contains(&a) && (LOOP_A.contains(&b) || LOOP_B.contains(&b)))
            || (LOOP_A.contains(&b) && LOOP_B.contains(&a)))
}

/// the colours a rock of the loop makes (empty: colourless). Kinnan adds mana of the same kind
fn rock_colours(g: &Game, p: PlayerId, c: CardId) -> Colors {
    let cols = g.db.get(c).tags.str(Tag::Rock).and_then(|r| r.split(':').nth(1)).unwrap_or("");
    match cname(g, c) {
        "Mox Amber" => Colors::from_letters("GU"), // the legend here is Kinnan
        _ if cols.contains('A') => Colors::from_letters("WUBRG"),
        _ if cols.contains('I') => g.player(p).ident, // Arcane Signet: the commander's identity
        _ => Colors::from_letters(cols),
    }
}

/// the loop's cast of rock `c`, paid with the mana of the other rock, gets through (Chalice of the Void by its mana
/// value, Void Mirror unless that mana is coloured, a Vexing Bauble for a free one)
fn loop_cast(g: &Game, p: PlayerId, c: CardId, other: CardId) -> bool {
    let cost = cost_of(g, p, c);
    let spent = cost.total();
    let coloured = spent > 0 && rock_colours(g, p, other) != Colors::NONE;
    let spell = Ctx { mana_spent: spent, mana_colored: coloured, ..Ctx::default() };
    !crate::engine::cast::would_be_countered(g, p, c, &spell)
}

/// under a tax: do the two rocks make (with Kinnan's one more each) more than their two casts cost?
fn rocks_pay(g: &Game, p: PlayerId, a: CardId, b: CardId) -> bool {
    let made = |c: CardId| {
        g.db.get(c).tags.str(Tag::Rock).and_then(|r| r.split(':').next()).and_then(|n| n.parse().ok()).unwrap_or(0)
    };
    let printed = |c: CardId| g.db.get(c).cmc;
    // (Kinnan's one more for each rock, under a mana doubler three times what the rock prints)
    let bonus = crate::engine::hooks::total_count(g, crate::hooks::Event::NonlandManaBonus, p).max(1) as u32;
    let pair = (made(a) + made(b)) * check::doubled(g, p) + 2 * bonus;
    let spare = pair.saturating_sub(printed(a) + printed(b) + 1);
    check::loop_tax_beside_horror(g, p, a)
        .zip(check::loop_tax_beside_horror(g, p, b))
        .is_some_and(|(x, y)| x + y == 0 || x + y <= spare)
}

/// (the rock on the battlefield, the rock in hand that is cast and bounces it)
fn rock_pair(g: &Game, p: PlayerId) -> Option<(PermId, CardId)> {
    // each rock is tapped again the moment it is recast
    if crate::engine::repl::would_enter_tapped(g, p, true) {
        return None;
    }
    for &m in &g.player(p).perms {
        let Some(out) = g.perm(m).cd.filter(|_| check::mana_works(g, p, m)) else { continue };
        for &c in &g.player(p).hand {
            if loop_pair(nm(g, m), cname(g, c))
                && castable(g, p, c, "hand")
                && check::mana_works_once_out(g, p, c)
                && loop_cast(g, p, c, out)
                && loop_cast(g, p, out, c)
                && rocks_pay(g, p, c, out)
            {
                return Some((m, c));
            }
        }
    }
    None
}

/// unbounded mana from the rocks: whom Walking Ballista takes out (`combos::mana_sink`, Thrasios drawing the deck to it),
/// and whom Thrasios drawing into Finale of Devastation attacks. A Ballista Kinnan's own ability finds has no counters,
/// but with {G} and {U} without limit the ability finds Thrasios, who is no Human.
fn horror_takes(g: &Game, p: PlayerId) -> Takes {
    let Some((m, c)) = rock_pair(g, p) else { return Takes::none() };
    let unlimited = g.perm(m).cd.map_or(Colors::NONE, |out| rock_colours(g, p, out)).union(rock_colours(g, p, c));
    let out = bf(g, p, THRASIOS);
    let found = out.is_none()
        && !crate::engine::repl::contained(g)
        && unlimited.has('G')
        && unlimited.has('U')
        && bf(g, p, KINNAN).is_some_and(|k| check::works(g, p, k))
        && in_lib(g, p, THRASIOS)
        && !stopped_once_out(g, p, THRASIOS, true);
    let supply = combos::Supply { unlimited, thrasios: true, thrasios_coming: found, ..Default::default() };
    let takes = combos::mana_sink(g, p, &supply, &[]);
    let thrasios = found || out.is_some_and(|t| check::works(g, p, t));
    let green = unlimited.has('G') || can_pay(g, p, 0, "GG", false);
    if takes.full(g, p) || !thrasios || !green || !combos::draws_freely(g, p) || !finale_castable(g, p) {
        return takes;
    }
    takes.and(finale_takes(g, p))
}

fn ready_horror(g: &Game, p: PlayerId) -> Ready {
    let Some(k) = bf(g, p, KINNAN).filter(|&k| check::works(g, p, k)) else { return no() };
    let Some((_, rock)) = rock_pair(g, p) else { return no() };
    // the two rocks are cast again and again
    if !check::recasts(g, p, rock, "hand") || horror_takes(g, p).is_empty() {
        return no();
    }
    let mut parts: Vec<Mana> = vec![cost(g, p, rock)];
    let horror = bf(g, p, HORROR);
    if horror.is_none() {
        let Some(h) = in_hand(g, p, HORROR) else { return no() };
        // the Horror, then the rock again and again
        if !casts_in_a_row(g, p, &[(h, "hand"), (rock, "hand"), (rock, "hand")]) {
            return no();
        }
        parts.push(cost(g, p, h));
    }
    if !affordable(g, p, &parts) {
        return no();
    }
    (true, [Some(k), horror].into_iter().flatten().collect(), vec![])
}

fn horror_in(g: &mut Game, p: PlayerId) -> Res<bool> {
    cast_unless_out(g, p, HORROR)
}

fn horror_keys(g: &Game, p: PlayerId) -> Vec<PermId> {
    [bf(g, p, KINNAN), bf(g, p, HORROR)].into_iter().flatten().collect()
}

/// cast the rock in hand; Hullbreaker Horror's trigger bounces the other one
fn cast_loop_rock(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some((_, c)) = rock_pair(g, p) else { return Ok(false) };
    let Some(prefix) = check::horror_prefix(g, p, c) else { return Ok(false) };
    for extra in prefix {
        let name = cname(g, extra).to_string();
        if !cast_hand(g, p, &name)? {
            return Ok(false);
        }
    }
    let name = cname(g, c).to_string();
    cast_hand(g, p, &name)
}

const HORROR_STEPS: [Step; 5] = [
    step("cast Hullbreaker Horror (flash, can't be countered)", StepKind::Spell, horror_in).billed(bill_horror),
    held("Kinnan and Hullbreaker Horror stay in play", horror_keys),
    step("cast the first rock (a counter on any loop spell ends the loop)", StepKind::Spell, cast_loop_rock)
        .billed(bill_rock),
    trig(
        "Hullbreaker Horror's trigger returns the other rock to its owner's hand",
        StepKind::Trigger,
        horror_src,
        done,
    ),
    trig("Kinnan's ability puts the winner onto the battlefield (infinite mana)", StepKind::Ability, kinnan_src, done),
];

// ================================================================== Godo: Goblin Welder + Goblin Engineer
fn is_art(g: &Game, m: PermId) -> bool {
    crate::engine::values::is_artifact_perm(g, m)
}

/// an artifact the Welder can give up that is not one of the two Equipment
fn spare_artifact(g: &Game, p: PlayerId) -> bool {
    g.player(p)
        .perms
        .iter()
        .any(|&m| live(g, m) && is_art(g, m) && !matches!(nm(g, m), "Helm of the Host" | "Hammer of Nazahn"))
}

fn welder_ready_piece(g: &Game, p: PlayerId) -> Option<PermId> {
    bf(g, p, WELDER).filter(|&m| !g.perm(m).tapped && !g.perm(m).sick && check::works(g, p, m))
}

fn ready_welder(g: &Game, p: PlayerId) -> Ready {
    let Some(godo) = gd::godo_base(g, p) else { return no() };
    let Some(eng) = in_hand(g, p, ENGINEER) else { return no() };
    // (the Engineer puts Helm into the graveyard for the Welder to take back)
    if welder_ready_piece(g, p).is_none()
        || !check::graveyard_works(g, p)
        || !spare_artifact(g, p)
        || !in_lib(g, p, gd::HAMMER)
        || bf(g, p, gd::HAMMER).is_some()
        || !gd::godo_after(g, p, eng) // the Engineer and Godo are two spells
        || !affordable(g, p, &[godo, cost(g, p, eng)])
    {
        return no();
    }
    ok_ready()
}

fn cast_engineer(g: &mut Game, p: PlayerId) -> Res<bool> {
    Ok(cast_hand(g, p, ENGINEER)? && bf(g, p, ENGINEER).is_some())
}

/// the Engineer's enter trigger (the engine ran it, with its answer window) put Helm into the graveyard
fn helm_in_gy(g: &mut Game, p: PlayerId) -> Res<bool> {
    Ok(in_gy(g, p, gd::HELM).is_some() && bf(g, p, WELDER).is_some())
}

/// the Welder swaps a spent rock for the Helm in the graveyard (the engine's own ability and its window); Hammer's
/// trigger attaches the Helm as it enters
fn welder_swap(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(w) = bf(g, p, WELDER) else { return Ok(false) };
    welder_go(g, w, p, 0)?;
    Ok(bf(g, p, gd::HELM).is_some() && gd::helm_on_godo(g, p))
}

const WELDER_STEPS: [Step; 7] = [
    step("cast Goblin Engineer", StepKind::Spell, cast_engineer).billed(bill_engineer),
    step("Goblin Engineer's enter trigger puts Helm of the Host into the graveyard", StepKind::Engine, helm_in_gy),
    gd::S_CAST,
    gd::S_FETCH_HAMMER,
    step("Goblin Welder swaps a spent rock for Helm of the Host; Hammer attaches it", StepKind::Engine, welder_swap),
    gd::S_COMBAT,
    gd::S_LOOP,
];

// ================================================================== Godo: the rebuild with Godo already out
/// Godo is on the battlefield with Hammer of Nazahn, Helm still in the library (his first trigger was answered): a copy
/// of Godo has an enter trigger of its own that fetches Helm
fn rebuild_base(g: &Game, p: PlayerId) -> bool {
    bf(g, p, gd::GODO).is_some()
        && bf(g, p, gd::HAMMER).is_some()
        && bf(g, p, gd::HELM).is_none()
        && in_lib(g, p, gd::HELM)
        && gd::godo_fetches(g, p)
}

fn ready_rebuild_mirror(g: &Game, p: PlayerId) -> Ready {
    let (true, Some(c)) = (rebuild_base(g, p), gd::mirror_card(g, p)) else { return no() };
    if affordable(g, p, &[cost(g, p, c)]) && castable(g, p, c, "hand") { ok_ready() } else { no() }
}

fn ready_rebuild_jaxis(g: &Game, p: PlayerId) -> Ready {
    let (true, Some(j)) = (rebuild_base(g, p), gd::jaxis_plan(g, p)) else { return no() };
    // (a Jaxis still in hand is a spell)
    let blitz = in_hand(g, p, gd::JAXIS).filter(|_| bf(g, p, gd::JAXIS).is_none());
    if affordable(g, p, &[j]) && blitz.is_none_or(|c| castable(g, p, c, "hand")) { ok_ready() } else { no() }
}

fn ready_rebuild_spell(g: &Game, p: PlayerId) -> Ready {
    let (true, Some(c)) = (rebuild_base(g, p), gd::token_copier(g, p)) else { return no() };
    if affordable(g, p, &[cost(g, p, c)]) && castable(g, p, c, "hand") { ok_ready() } else { no() }
}

// ================================================================== Godo: Basalt Monolith + a copied Kinnan
fn opp_kinnan(g: &Game, p: PlayerId) -> Option<PermId> {
    g.opps(p).find_map(|q| bf(g, q, KINNAN))
}

/// Heat Shimmer (a token copy of any creature) or Cursed Mirror (becomes a copy)
fn kinnan_copier(g: &Game, p: PlayerId) -> Option<CardId> {
    in_hand(g, p, SHIMMER).or_else(|| in_hand(g, p, gd::MIRROR))
}

fn ready_basalt_kinnan(g: &Game, p: PlayerId) -> Ready {
    let Some(godo) = gd::godo_base(g, p) else { return no() };
    let (Some(b), Some(_), Some(c)) = (bf(g, p, BASALT), opp_kinnan(g, p), kinnan_copier(g, p)) else { return no() };
    if !check::works(g, p, b) || !check::mana_works(g, p, b) {
        return no();
    }
    let start = if g.perm(b).tapped { 3 } else { 0 }; // a tapped Monolith is untapped with {3} first
    // The copier is paid from lands, and so are Godo's coloured pips: the loop makes only colourless mana (Basalt
    // Monolith {C}{C}{C}, the copy adds one more {C}), which pays Godo's generic part and the equip, never his {R}.
    // the copy and Godo are two spells
    if !gd::godo_after(g, p, c) || !affordable(g, p, &[cost(g, p, c), gd::extra(start, &godo.1)]) {
        return no();
    }
    ok_ready()
}

fn copy_kinnan(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(k) = opp_kinnan(g, p) else { return Ok(false) };
    // Basalt Monolith is tapped for {C}{C}{C} first and pays the copier's generic cost, so the lands keep the coloured
    // pips (the copier's {R} and Godo's {R}) that `ready_basalt_kinnan` counted on them
    if let Some(b) = bf(g, p, BASALT).filter(|&b| g.perm(b).tapped) {
        if !pay(g, p, 3, "", false)?.ok() {
            return Ok(false); // a Monolith tapped on an earlier turn does not untap by itself
        }
        g.perm_mut(b).tapped = false;
    }
    if let Some(b) = bf(g, p, BASALT).filter(|&b| !g.perm(b).tapped) {
        g.perm_mut(b).tapped = true;
        g.player_mut(p).mana.add(Kind::C, 3);
    }
    if let Some(c) = in_hand(g, p, SHIMMER) {
        return Ok(gd::cast_copy_spell(g, p, c, k, true)? && bf(g, p, KINNAN).is_some());
    }
    Ok(cast_hand(g, p, gd::MIRROR)? && bf(g, p, gd::MIRROR).is_some())
}

fn copied_kinnan_keys(g: &Game, p: PlayerId) -> Vec<PermId> {
    [bf(g, p, KINNAN).or_else(|| bf(g, p, gd::MIRROR)), bf(g, p, BASALT)].into_iter().flatten().collect()
}

/// tap Basalt for {C}{C}{C}, Kinnan's copy adds {C}{C}{C}, pay {3} to untap: unlimited colourless mana
fn infinite_colourless(g: &mut Game, p: PlayerId) -> Res<bool> {
    g.player_mut(p).mana.add(Kind::C, 60); // colourless: coloured pips come from real sources
    crate::glog!(g, "    Basalt Monolith + Kinnan: unlimited mana");
    Ok(true)
}

const S_EQUIP_LOOP: Step = Step {
    label: "equip Helm of the Host to Godo (paid from the loop)",
    kind: StepKind::Equip,
    src: gd::helm_src,
    pay: (0, ""),
    run: gd::equip_helm,
    keys: no_keys,
    bill: crate::impls::combos::no_bill,
};

const BASALT_KINNAN_STEPS: [Step; 8] = [
    step("a copy of the opposing Kinnan (Heat Shimmer / Cursed Mirror)", StepKind::Spell, copy_kinnan)
        .billed(bill_shimmer),
    held("the Kinnan copy and Basalt Monolith stay in play", copied_kinnan_keys),
    step("the loop makes unlimited colourless mana", StepKind::Engine, infinite_colourless),
    gd::S_CAST,
    gd::S_FETCH_HELM,
    S_EQUIP_LOOP,
    gd::S_COMBAT,
    gd::S_LOOP,
];

// ------------------------------------------------------------------ the table
/// the combos of this module (chained after the others by `combos::all`)
pub static COMBOS: [Combo; 11] = [
    combo(
        "Kinnan + Basalt Monolith + Thrasios (draw the deck)",
        &[QUIET, &[KINNAN], &[BASALT], &[THRASIOS]],
        ready_thrasios,
        &THRASIOS_STEPS,
        finale_takes,
    ),
    combo(
        "Kinnan + Basalt Monolith + Mirage Mirror ({U}{G} outlet)",
        &[QUIET, &[KINNAN], &[BASALT], &[MIRAGE]],
        ready_mirage,
        &MIRAGE_STEPS,
        finale_takes,
    ),
    combo(
        "Underworld Breach + Lion's Eye Diamond + Brain Freeze (Thassa's Oracle finish)",
        &[QUIET, &[BREACH], &[LED], &[BRAIN_FREEZE], &[ORACLE]],
        ready_breach_oracle,
        &BREACH_ORACLE_STEPS,
        breach_oracle_takes,
    ),
    Combo {
        name: "Underworld Breach + Lion's Eye Diamond + Brain Freeze (at the table)",
        groups: &[QUIET, &[BREACH], &[LED], &[BRAIN_FREEZE], &[ORACLE]],
        ready: ready_breach_table,
        mana: (0, ""),
        finish: Some(table_finish),
        xcost: &[],
        steps: &BREACH_TABLE_STEPS,
        takes: Some(check::milled),
    },
    Combo {
        name: "Ad Nauseam into a win",
        groups: &[QUIET, &[AD], &[ORACLE]],
        ready: ad_ready,
        mana: (0, ""),
        finish: Some(ad_finish),
        xcost: &[],
        steps: &AD_STEPS,
        takes: Some(ad_takes),
    },
    combo(
        "Hullbreaker Horror + Kinnan + two rocks cast between each other",
        &[QUIET, &[KINNAN], &[HORROR], &["Mox Amber", "Sol Ring", "Mox Opal", "Grim Monolith", "Mana Vault"]],
        ready_horror,
        &HORROR_STEPS,
        horror_takes,
    ),
    combo(
        "Goblin Welder + Goblin Engineer, then Godo",
        &[QUIET, &[gd::GODO], &[gd::HELM], &[gd::HAMMER], &[WELDER], &[ENGINEER]],
        ready_welder,
        &WELDER_STEPS,
        gd::godo_takes,
    ),
    combo(
        "Godo already out, Hammer out: Cursed Mirror / Sculpting Steel as a second Godo",
        &[QUIET, &[gd::GODO], &[gd::HELM], &[gd::HAMMER], &[gd::MIRROR, gd::STEEL]],
        ready_rebuild_mirror,
        &REBUILD_MIRROR,
        gd::godo_takes,
    ),
    combo(
        "Godo already out, Hammer out: Jaxis blitzes a copy of Godo",
        &[QUIET, &[gd::GODO], &[gd::HELM], &[gd::HAMMER], &[gd::JAXIS]],
        ready_rebuild_jaxis,
        &REBUILD_JAXIS,
        gd::godo_takes,
    ),
    combo(
        "Godo already out, Hammer out: a token copy spell on Godo",
        &[QUIET, &[gd::GODO], &[gd::HELM], &[gd::HAMMER], gd::TOKEN_COPIERS],
        ready_rebuild_spell,
        &REBUILD_SPELL,
        gd::godo_takes,
    ),
    combo(
        "Godo + Basalt Monolith + a copied Kinnan",
        &[QUIET, &[gd::GODO], &[gd::HELM], &[BASALT], &[SHIMMER, gd::MIRROR]],
        ready_basalt_kinnan,
        &BASALT_KINNAN_STEPS,
        gd::godo_takes,
    ),
];

const REBUILD_MIRROR: [Step; 5] = [gd::S_MIRROR, gd::S_MIRROR_TRIGGER, gd::S_WORN, gd::S_COMBAT, gd::S_LOOP];
const REBUILD_JAXIS: [Step; 5] = [gd::S_JAXIS_IN, gd::S_JAXIS_COPY, gd::S_WORN, gd::S_COMBAT, gd::S_LOOP];
const REBUILD_SPELL: [Step; 4] = [gd::S_COPY_SPELL, gd::S_WORN, gd::S_COMBAT, gd::S_LOOP];

// what each step's casts will cost (`Step::bill`)
fn bill_oracle(g: &Game, p: PlayerId) -> Vec<Later> {
    let oracle = spell_bill(g, p, in_hand(g, p, ORACLE).filter(|_| bf(g, p, ORACLE).is_none()));
    let exiler = spell_bill(g, p, in_hand(g, p, CONSULT).or_else(|| in_hand(g, p, PACT)));
    let (a, b) = if check::instant_speed_ok(g, p) { (oracle, exiler) } else { (exiler, oracle) };
    a.into_iter().chain(b).collect()
}

fn bill_basalt(g: &Game, p: PlayerId) -> Vec<Later> {
    bf(g, p, BASALT).map(|b| Later::ability(if g.perm(b).tapped { 3 } else { 0 }, "GG")).into_iter().collect()
}

/// a permanent a step casts unless it is out already
fn bill_out(g: &Game, p: PlayerId, name: &str) -> Vec<Later> {
    spell_bill(g, p, in_hand(g, p, name).filter(|_| bf(g, p, name).is_none()))
}

fn bill_breach(g: &Game, p: PlayerId) -> Vec<Later> {
    bill_out(g, p, BREACH)
}

fn bill_led(g: &Game, p: PlayerId) -> Vec<Later> {
    bill_out(g, p, LED)
}

fn bill_ad(g: &Game, p: PlayerId) -> Vec<Later> {
    spell_bill(g, p, in_hand(g, p, AD))
}

/// the line the dig is for: the mana `ad_ready` asks for besides Ad Nauseam's own, so that nothing paid before the line
/// is found (a protection spell, an opponent's tax) takes it
fn bill_found(g: &Game, p: PlayerId) -> Vec<Later> {
    if oracle_dig(g, p) {
        vec![Later::ability(0, "UUB")]
    } else if breach_dig(g, p) {
        vec![Later::ability(1, "R")]
    } else {
        vec![]
    }
}

/// Thassa's Oracle with an exile spell can be found and paid for after Ad Nauseam
fn oracle_dig(g: &Game, p: PlayerId) -> bool {
    in_hand_or_lib(g, p, ORACLE)
        && (in_hand_or_lib(g, p, CONSULT) || in_hand_or_lib(g, p, PACT))
        && can_pay(g, p, 3, "BBUUB", false)
}

/// the Underworld Breach line can be found and paid for after Ad Nauseam
fn breach_dig(g: &Game, p: PlayerId) -> bool {
    in_hand_or_lib(g, p, BREACH)
        && in_hand_or_lib(g, p, LED)
        && in_hand_or_lib(g, p, BRAIN_FREEZE)
        && can_pay(g, p, 4, "BBR", false)
}

fn bill_horror(g: &Game, p: PlayerId) -> Vec<Later> {
    bill_out(g, p, HORROR)
}

fn bill_rock(g: &Game, p: PlayerId) -> Vec<Later> {
    let Some((_, c)) = rock_pair(g, p) else { return vec![] };
    let Some(mut cards) = check::horror_prefix(g, p, c) else { return vec![] };
    cards.push(c);
    cards.into_iter().flat_map(|c| spell_bill(g, p, Some(c))).collect()
}

fn bill_engineer(g: &Game, p: PlayerId) -> Vec<Later> {
    bill_out(g, p, ENGINEER)
}

fn bill_shimmer(g: &Game, p: PlayerId) -> Vec<Later> {
    spell_bill(g, p, in_hand(g, p, SHIMMER).or_else(|| in_hand(g, p, gd::MIRROR)))
}
