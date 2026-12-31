//! The line planner (AI foundations step 2, `documents/audit/ai-foundations/step2-planner.md`): a goal-directed search for the
//! Tier 6 decks (`t6_plans::T6_KEYS`), run before the utility AI in `brain::main` and in the end-of-turn window.
//!
//! The goals are the catalogued lines (`combos::all()`): a line is reached when it is ready, affordable (the rituals
//! in hand counted) and cleared by the table (`t6_table::go_ok`), exactly the test `combos::combo_options` makes before
//! it offers a line. The planner never invents a line, and it never reads a card it can't see.
//!
//! **The search.** A breadth-first search over own-turn plays, each made for real on a copy of the game
//! (`search::clone`), at most `MAX_DEPTH` plays deep and `MAX_NODES` copies a call. Only these plays are expanded:
//! - mana: a ritual that nets mana, a rock, a Mox (Mox Diamond, Chrome Mox), Lotus Petal, a mana creature (for next
//!   turn); lands and untapped mana permanents are paid from as any cast pays, Spirit Guides count as mana in hand;
//! - a land from hand while the land drop is still to come (a land a tutor found);
//! - a tutor, for a chosen card (`Player::plan_tutor`, which `decks::tutor_pick` and the ability language's search
//!   take when the card meets the tutor's own restriction): a missing piece of one of the deck's lines, or the mana a
//!   complete line lacks (`combos::plan_mana_targets`);
//! - a permanent piece of one of the deck's lines (Kinnan, Basalt Monolith, Underworld Breach, Lion's Eye Diamond),
//!   from hand or the command zone.
//!
//! A card the deck's plan slot keeps in hand now (`t6_plans::prio` of 0 or less: Dack Fayden while the table can
//! answer it) is never played. Draw spells are not expanded: their cards are unknown. Opponents never act in a copy (`Game::plan_for`): what the
//! table may do is `go_ok`'s job, as at the real table, and their hidden hands are never consulted.
//!
//! **This turn** (`plan_this_turn`): the shortest sequence after which a line is reached. Among those of one length:
//! the most protection kept in hand, then the most cards left.
//!
//! **Next turn** (`plan_next_turn`): when nothing reaches a line this turn, the play that makes a line ready and
//! affordable on the deck's next turn. Each position the search reached is carried to the next turn (`next_turn`):
//! everything untaps, summoning sickness ends, the card the deck knows is on top is drawn (no other draw is
//! counted), a land is played if one is in hand, and free mana artifacts in hand (Lotus Petal, a Mox) are cast.
//! The rituals and Spirit Guides in hand are counted by the line's own mana test. The positions are ranked by: a line
//! ready next turn, then the most protection kept, then the most cards left, then the fewest plays (the order the
//! search found them in breaks the last ties, so the choice is deterministic). Nothing is chosen when passing already
//! leaves a line ready next turn. A plan that starts with an instant tutor waits for the end-of-turn window: the main
//! phase keeps its mana up (`Decision::Reserve`) and the window casts it.
//!
//! `Settings::planner_progress` (env PLANNER_PROGRESS=1, off by default) adds a fallback: when nothing leaves a line
//! ready next turn, a tutor plan that brings the closest line nearer (fewer piece groups missing). It measured slower
//! (a tutor spent early can't fetch whichever piece is missing later, and a tutor to the top costs the draw).
//!
//! **The land drop** (`choose_land`): at the start of the turn each land in hand, and each land a fetch land can find,
//! is played on a copy and the plan read from there. The usual land choice stands unless another reaches a line
//! sooner (this turn, then next turn): the colours a line needs are what the usual choice misses.
//!
//! The planner runs only in the real game (not in look-ahead playouts) and never touches the real game's random
//! numbers: every play is made on a copy, which has its own.

use super::act;
use crate::engine::mana::{can_pay_spell, cost_of, cost_of_x, ritual_net};
use crate::flow::Res;
use crate::hooks::Action;
use crate::ids::{CardId, PlayerId};
use crate::impls::combos;
use crate::state::{Game, Step as TurnStep};
use crate::tag::Tag;

/// the most plays in a plan before its line (this turn) or its end (next turn)
pub const MAX_DEPTH: usize = 6;
/// the most game copies one planner call plays on (each a play made on a copy)
pub const MAX_NODES: usize = 120;
/// engine steps a copy may take for one play (a runaway play is dropped)
const PLAY_WORK: u64 = 4_000;
/// the most cards one tutor is tried for: the pieces first, then mana
const MAX_TARGETS: usize = 6;
/// the most mana cards a tutor is tried for
const MAX_MANA_TARGETS: usize = 3;

/// one play of a plan
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// cast this card (mana or a piece) from hand, or a commander from the command zone
    Cast(CardId),
    /// cast this tutor for that card
    Tutor(CardId, CardId),
    /// play this land from hand
    Land(CardId),
    /// go for this line (an index into `combos::all()`)
    Go(usize),
}

/// where a tutor puts the card it finds
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dest {
    Hand,
    Top,
}

/// what the planner wants done at a main-phase decision
#[derive(Clone, Debug, PartialEq)]
pub enum Decision {
    /// no plan: the utility AI decides, as before
    None,
    /// make this play now: the first of the plan (`why`: `WINS`, `READY` or `CLOSER`)
    Play { step: Step, plan: Vec<Step>, why: &'static str },
    /// the plan's first play is this instant tutor at the end of the turn before ours: keep its mana up
    Reserve { tutor: CardId, plan: Vec<Step> },
}

/// does the planner decide for p here: a Tier 6 deck, the planner on (`Settings::planner`), the real game (not a
/// look-ahead playout, not a planner copy), and not a person's seat
pub fn applies(g: &Game, p: PlayerId) -> bool {
    g.settings.planner
        && !g.in_search
        && g.plan_for.is_none()
        && crate::impls::t6_plans::is_t6(g, p)
        && !crate::human::is_human(g, p)
}

// ------------------------------------------------------------------ the plays
fn name(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

/// What tutor `c` can find for p and where it puts it: (where, the cards in p's library it may legally take). None for
/// a card the planner doesn't model as a tutor: creature tutors that tutor as they enter (Ranger-Captain), X tutors
/// (Chord of Calling, Finale: X is all the spare mana), pile tutors (Intuition, Gifts: an opponent chooses), Gamble (a
/// random discard), and land searches. The restriction is the one the card resolves with: its hand-written resolve,
/// else its ability-language search filter (Enlightened Tutor: an artifact or enchantment), else its `tut` tag.
pub fn tutor_targets(g: &Game, p: PlayerId, c: CardId) -> Option<(Dest, Vec<CardId>)> {
    let (dest, ok) = tutor_rule(g, c)?;
    // Ringsight (`tut=legcol`): what it finds depends on p's legendary creatures, which `tutor_rule` can't see
    let legcol = (g.db.get(c).tags.str(Tag::Tut) == Some("legcol")).then(|| crate::ai::decks::tut_kind(g, p, "legcol"));
    let ok = |x: CardId| match &legcol {
        Some(k) => crate::ai::decks::tutor_ok(g, k, x),
        None => ok(x),
    };
    let mut v: Vec<CardId> = vec![];
    for x in crate::engine::zones::searchable(g, p) {
        if ok(x) && !v.contains(&x) {
            v.push(x);
        }
    }
    Some((dest, v))
}

/// what kind of card tutor `c` finds (see `tutor_targets`): where it puts it, and whether a card qualifies
pub type TutorRule<'a> = (Dest, Box<dyn Fn(CardId) -> bool + 'a>);

/// the rule `tutor_targets` applies, card by card (the goldfish report's best case reads it too)
pub fn tutor_rule(g: &Game, c: CardId) -> Option<TutorRule<'_>> {
    let d = g.db.get(c);
    // --- t6-ai: Trophy Mage is a creature, but a plain tutor as it enters: an artifact with mana value 3 to the hand
    // (Basalt Monolith for Kinnan). The planner casts it for the artifact and then casts the artifact.
    if &*d.name == "Trophy Mage" {
        return Some((
            Dest::Hand,
            Box::new(move |x| {
                let xd = g.db.get(x);
                xd.types.has(crate::cards::Types::ARTIFACT) && xd.cmc == 3
            }),
        ));
    }
    if d.land || d.perm || d.tag(Tag::Xtutor) {
        return None;
    }
    if g.registry.get(c).is_some_and(|i| i.resolve.is_some()) {
        // hand-written spells: the two that are plain tutors
        return match &*d.name {
            "Beseech the Mirror" => Some((Dest::Hand, Box::new(|_| true))),
            "Worldly Tutor" => Some((Dest::Top, Box::new(move |x| g.db.get(x).creature))),
            // --- c1-t6-lines: sacrifice an artifact, search an artifact, onto the battlefield for the mana difference
            "Transmute Artifact" => {
                Some((Dest::Hand, Box::new(move |x| g.db.get(x).types.has(crate::cards::Types::ARTIFACT))))
            }
            _ => None,
        };
    }
    if d.has_dsl() {
        use crate::dsl::model::{Ability, To};
        for a in d.abilities.iter() {
            let Ability::Spell { effects } = a else { continue };
            let Some(e) = effects.iter().find(|e| e.kind == "search") else { continue };
            let f = e.filter.clone().unwrap_or_default();
            if f.kind.as_deref() == Some("land") {
                return None; // land searches go to the battlefield or take a basic, not the chosen card
            }
            let dest = match &e.to {
                Some(To::Zone(z)) if z == "top" => Dest::Top,
                Some(To::Zone(z)) if z == "hand" => Dest::Hand,
                None => Dest::Hand,
                _ => return None,
            };
            return Some((dest, Box::new(move |x| crate::dsl::card_matches(g, x, Some(&f)))));
        }
        return None;
    }
    if d.tag(Tag::Seal) {
        return Some((Dest::Top, Box::new(|_| true))); // Vampiric Tutor, Imperial Seal
    }
    let k = d.tags.str(Tag::Tut)?;
    let dest = if d.tag(Tag::Top) { Dest::Top } else { Dest::Hand };
    Some((dest, Box::new(move |x| crate::ai::decks::tutor_ok(g, k, x))))
}

/// --- t6-xtutor: the restriction of a creature X tutor (`Settings::xtutor`): Finale of Devastation, Chord of Calling and
/// Nature's Rhythm take any creature, Green Sun's Zenith a green one, Invasion of Ikoria a non-Human. They put it onto
/// the battlefield, and the planner pays X = its mana value (`Player::plan_x`), so the mana left stays for the line.
/// (Finale's graveyard search is left out. Mind Twist, Reshape, Genesis Wave and Hydra, Walking Ballista: not creature
/// tutors toward a line. Pile tutors, Intuition and Gifts Ungiven: an opponent chooses.)
pub fn xtutor_rule(g: &Game, c: CardId) -> Option<Box<dyn Fn(CardId) -> bool + '_>> {
    let d = g.db.get(c);
    if !g.settings.xtutor || d.land || d.perm || !d.tag(Tag::Xtutor) {
        return None;
    }
    xtutor_filter(g, c)
}
/// The real eligibility filter, independent of whether line planning is enabled.
pub fn xtutor_filter(g: &Game, c: CardId) -> Option<Box<dyn Fn(CardId) -> bool + '_>> {
    let d = g.db.get(c);
    let creature = |x: CardId| g.db.get(x).creature;
    match &*d.name {
        "Finale of Devastation" | "Chord of Calling" | "Nature's Rhythm" => Some(Box::new(creature)),
        "Green Sun's Zenith" => Some(Box::new(move |x| creature(x) && g.db.get(x).colors.has('G'))),
        "Invasion of Ikoria // Zilortha, Apex of Ikoria" => {
            Some(Box::new(move |x| creature(x) && !g.db.get(x).has_subtype("human")))
        }
        // --- t6-ai: Whir of Invention: an artifact onto the battlefield; improvise taps artifacts for part of X (`pay_x`)
        "Whir of Invention" => Some(Box::new(move |x| g.db.get(x).types.has(crate::cards::Types::ARTIFACT))),
        _ => None,
    }
}

/// --- t6-xtutor: the X a planned tutor step pays (the mana value of the card it finds); 0 for any other play
pub fn tutor_x(g: &Game, s: Step) -> u32 {
    match s {
        Step::Tutor(c, t) if xtutor_rule(g, c).is_some() => g.db.get(t).cmc,
        _ => 0,
    }
}

/// --- t6-ai: the mana a planned tutor step pays for its X: `tutor_x`, less the artifacts Whir of Invention taps to
/// improvise (each pays for one). The cast pays this (`Player::plan_x`); the artifacts add theirs when it resolves.
pub fn pay_x(g: &Game, p: PlayerId, s: Step) -> u32 {
    let x = tutor_x(g, s);
    match s {
        Step::Tutor(c, _) if &*g.db.get(c).name == "Whir of Invention" => {
            // (a land that is an artifact is left to the payment: it may be tapped for its mana)
            let arts = crate::impls::rules2::improvise_arts(g, p);
            let n = arts.iter().filter(|m| !g.player(p).lands.contains(m)).count() as u32;
            x.saturating_sub(n + crate::impls::rules2::improvise_tokens(g, p))
        }
        _ => x,
    }
}

/// a card that makes mana for the planner: a ritual that nets mana, a rock, a Mox, Lotus Petal, or a mana creature
fn mana_card(g: &Game, p: PlayerId, c: CardId) -> bool {
    let d = g.db.get(c);
    if d.land {
        return false;
    }
    if d.instant || d.sorcery {
        return ritual_net(g, p, c) > 0;
    }
    let t = &d.tags;
    if d.creature {
        return t.has(Tag::Dork);
    }
    t.has(Tag::Rock) || t.has(Tag::Moxd) || t.has(Tag::Chromemox)
}

/// the cards the deck knows it will draw next: its own known top cards, top last
fn known_top(g: &Game, p: PlayerId) -> Vec<CardId> {
    crate::engine::tutors::known_top(g, p)
}

/// The cards worth a tutor for p now: a card of each piece group of p's lines that p doesn't hold (in hand, on the
/// battlefield, among its lands, as a commander in the command zone), for the lines missing at most as many groups as
/// p holds tutors; then the mana a complete line lacks. The pieces first, by line order.
fn tutor_wants(g: &Game, p: PlayerId, tutors: usize) -> (Vec<CardId>, Vec<CardId>) {
    let lib = crate::engine::zones::searchable(g, p);
    let mut pieces: Vec<CardId> = vec![];
    for i in combos::audit_lines(g, p) {
        let groups = combos::audit_groups(i);
        let missing: Vec<&&[&str]> = groups.iter().filter(|grp| !combos::group_held(g, p, grp)).collect();
        // one group more than the tutors in hand: a tutor now brings the line nearer (`Settings::planner_progress`)
        let reach = tutors + usize::from(g.settings.planner_progress);
        if missing.is_empty() || missing.len() > reach {
            continue;
        }
        for grp in missing {
            for &x in &lib {
                if grp.contains(&name(g, x)) && !pieces.iter().any(|&y| name(g, y) == name(g, x)) {
                    pieces.push(x);
                }
            }
        }
    }
    let mut mana: Vec<CardId> = vec![];
    for x in combos::plan_mana_targets(g, p) {
        if !mana.iter().any(|&y| name(g, y) == name(g, x)) && !pieces.contains(&x) {
            mana.push(x);
        }
    }
    (pieces, mana)
}

/// the land drop is still to come on p's own turn
fn land_drop_left(g: &Game, p: PlayerId) -> bool {
    let pl = g.player(p);
    g.active == Some(p) && matches!(g.step, TurnStep::Main1 | TurnStep::Main2) && pl.land_turn != pl.turns as i32
}

/// --- c1-t6-lines: what a tutor needs besides its mana, for the card `t` it is to find: the extra mana (Transmute
/// Artifact: the difference in mana value to put the artifact onto the battlefield), and whether the cost can be paid
/// at all (Transmute: an artifact to sacrifice; Diabolic Intent: a creature, the commander too). `None`: it can't.
fn tutor_extra(g: &Game, p: PlayerId, tutor: CardId, t: CardId) -> Option<u32> {
    let d = g.db.get(tutor);
    if &*d.name == "Transmute Artifact" {
        let s = crate::impls::rules2::transmute_fodder(g, p)?;
        let sacked = crate::engine::values::mv_of(g, s);
        return Some(g.db.get(t).cmc.saturating_sub(sacked));
    }
    if d.tag(Tag::Needsac) {
        let any = g.player(p).perms.iter().any(|&m| g.is_creature(m) && !g.perm(m).phased && !g.perm(m).army);
        return any.then_some(0);
    }
    Some(0)
}

/// --- c1-t6-lines: the creature to cast so a sacrifice tutor (Diabolic Intent) has fodder: p has one in hand and no
/// creature on the battlefield. The cheapest castable one: a 0-cost commander (Rograkh) first.
fn fodder_cast(g: &Game, p: PlayerId, hand: &[CardId], castable_now: &dyn Fn(CardId, &str) -> bool) -> Option<Step> {
    let pl = g.player(p);
    if !hand.iter().any(|&c| g.db.get(c).tag(Tag::Needsac))
        || pl.perms.iter().any(|&m| g.is_creature(m) && !g.perm(m).phased && !g.perm(m).army)
    {
        return None;
    }
    let mut cands: Vec<(CardId, &str)> = pl.cmds_in_zone().map(|c| (c, "cmd")).collect();
    cands.extend(hand.iter().copied().filter(|&c| g.db.get(c).creature).map(|c| (c, "hand")));
    cands
        .into_iter()
        .filter(|&(c, z)| g.db.get(c).creature && castable_now(c, z))
        .min_by_key(|&(c, z)| {
            let (gn, pips) = cost_of(g, p, c);
            // (`cost_of` already adds a commander's tax outside the hand)
            (gn + pips.chars().count() as u32, z != "cmd")
        })
        .map(|(c, _)| Step::Cast(c))
}

/// The plays the planner tries from this position, in a fixed order: tutors (each for its wanted cards), pieces, mana,
/// then lands. Only cards in `known` (the hand at the start of the plan, and what its tutors found) are played.
/// `eot`: the end-of-turn window before p's turn: instants only.
fn plays(g: &Game, p: PlayerId, known: &[CardId], eot: bool) -> Vec<Step> {
    let pl = g.player(p);
    // `x`: the X of a creature X tutor, part of its cast cost and priced by `cost_of_x` (reducers apply to it); `extra`: mana
    // the card needs besides its cast (Transmute Artifact's difference in mana value, paid as it resolves), which no
    // reducer touches
    let castable_with = |c: CardId, zone: &str, x: u32, extra: u32, held_ok: bool| -> bool {
        let d = g.db.get(c);
        if eot && !(d.instant || d.tag(Tag::Flash)) {
            return false;
        }
        // the deck's plan slot keeps this card in hand now (Dack waits for the table's risk to drop, or for Silence)
        // --- t6-ai: not a creature X tutor held as a finisher (Finale, Green Sun's Zenith): the search casts it only
        // where a line is reached after it, and the line gives the finisher back (Witness returns Finale)
        if !held_ok && crate::impls::t6_plans::prio(g, p, c).is_some_and(|x| x <= 0.0) {
            return false;
        }
        if g.cast_checks() && !crate::engine::cast::castable(g, p, c, zone) {
            return false;
        }
        // (`cost_of` and `cost_of_x` already add a commander's tax outside the hand)
        let (gn, pips) = if x == 0 { cost_of(g, p, c) } else { cost_of_x(g, p, c, x as i32) };
        can_pay_spell(g, p, c, gn + extra, &pips, d.tag(Tag::Convoke))
    };
    let castable_at = |c: CardId, zone: &str, extra: u32| castable_with(c, zone, 0, extra, false);
    let castable_now = |c: CardId, zone: &str| castable_at(c, zone, 0);
    let hand: Vec<CardId> = pl.hand.iter().copied().filter(|c| known.contains(c)).collect();
    let tutors: Vec<(CardId, Dest, Vec<CardId>)> =
        hand.iter().filter_map(|&c| tutor_targets(g, p, c).map(|(d, t)| (c, d, t))).collect();
    let mut out = vec![];
    if !tutors.is_empty() {
        let (pieces, mana) = tutor_wants(g, p, tutors.len());
        let mut tried: Vec<&str> = vec![];
        for (c, _, legal) in &tutors {
            if tried.contains(&name(g, *c)) || !castable_now(*c, "hand") {
                continue; // a second copy of the same tutor finds the same cards
            }
            tried.push(name(g, *c));
            let mut n = 0;
            for &t in pieces.iter().chain(mana.iter().take(MAX_MANA_TARGETS)) {
                if n < MAX_TARGETS && legal.contains(&t) {
                    // --- c1-t6-lines: the tutor's own cost (a creature or an artifact to sacrifice, the mana to put
                    // the artifact onto the battlefield)
                    let Some(x) = tutor_extra(g, p, *c, t) else { continue };
                    if x > 0 && !castable_at(*c, "hand", x) {
                        continue;
                    }
                    out.push(Step::Tutor(*c, t));
                    n += 1;
                }
            }
        }
    }
    // --- t6-xtutor: the creature X tutors in hand, each for a wanted creature at X = its mana value; the search then
    // keeps only the casts after which a line is reached, so the mana the line needs afterwards is never spent
    let mut xtutors: Vec<(CardId, Vec<CardId>)> = vec![];
    for &c in &hand {
        if let Some(ok) = xtutor_rule(g, c) {
            xtutors.push((c, crate::engine::zones::searchable(g, p).into_iter().filter(|&x| ok(x)).collect()));
        }
    }
    if !xtutors.is_empty() {
        let (pieces, mana) = tutor_wants(g, p, tutors.len() + xtutors.len());
        let mut tried: Vec<&str> = vec![];
        for (c, legal) in &xtutors {
            if tried.contains(&name(g, *c)) {
                continue;
            }
            tried.push(name(g, *c));
            let mut n = 0;
            for &t in pieces.iter().chain(mana.iter().take(MAX_MANA_TARGETS)) {
                if n < MAX_TARGETS
                    && legal.contains(&t)
                    && castable_with(*c, "hand", pay_x(g, p, Step::Tutor(*c, t)), 0, true)
                {
                    out.push(Step::Tutor(*c, t));
                    n += 1;
                }
            }
        }
    }
    let mut piece_names: Vec<&str> = vec![];
    for i in combos::audit_lines(g, p) {
        for grp in combos::audit_groups(i) {
            if !combos::group_out(g, p, grp) {
                piece_names.extend(grp.iter().copied());
            }
        }
    }
    let mut cands: Vec<(CardId, &str)> = hand.iter().map(|&c| (c, "hand")).collect();
    cands.extend(pl.cmds_in_zone().map(|c| (c, "cmd")));
    let mut seen: Vec<&str> = vec![];
    for &(c, zone) in &cands {
        let d = g.db.get(c);
        // Thassa's Oracle is cast by its line (alone, it only looks at the top cards)
        let piece = d.perm && !d.land && piece_names.contains(&&*d.name) && &*d.name != "Thassa's Oracle";
        if !piece || seen.contains(&&*d.name) || !castable_now(c, zone) {
            continue;
        }
        seen.push(&d.name);
        out.push(Step::Cast(c));
    }
    // --- c1-t6-lines: a creature for a sacrifice tutor to eat (a free commander first)
    if let Some(s @ Step::Cast(f)) = fodder_cast(g, p, &hand, &castable_now)
        && !seen.contains(&&*g.db.get(f).name)
    {
        out.push(s);
    }
    for &c in &hand {
        let d = g.db.get(c);
        if seen.contains(&&*d.name) || !mana_card(g, p, c) || !castable_now(c, "hand") {
            continue;
        }
        if d.tag(Tag::Moxd) && !pl.hand.iter().any(|&x| g.db.get(x).land) {
            continue; // Mox Diamond with no land to discard goes to the graveyard
        }
        seen.push(&d.name);
        out.push(Step::Cast(c));
    }
    if !eot && land_drop_left(g, p) {
        let mut lands: Vec<&str> = vec![];
        for &c in &hand {
            if g.db.get(c).land && !lands.contains(&name(g, c)) {
                lands.push(name(g, c));
                out.push(Step::Land(c));
            }
        }
    }
    out
}

/// play a land from p's hand (the planner's land drop): `arg` is the card
fn play_land_plan(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let pl = g.player(p);
    if !pl.hand.contains(&c) || pl.land_turn == pl.turns as i32 {
        return Ok(false);
    }
    let pl = g.player_mut(p);
    let i = pl.hand.iter().position(|&x| x == c).unwrap();
    pl.hand.remove(i);
    crate::engine::zones::played_from_hand(g, p, c); // an exiled copy held in the hand is the one played
    crate::engine::turn::play_land_card(g, p, c, "plays")?;
    Ok(true)
}

/// make one play of a plan, in a copy or in the real game: true if it was made
pub fn perform(g: &mut Game, p: PlayerId, s: Step) -> Res<bool> {
    match s {
        Step::Cast(c) => act::perform(g, p, &Action::Cast { card: c, zone: None }),
        Step::Tutor(c, t) => {
            let x = xtutor_rule(g, c).map(|_| pay_x(g, p, s)); // --- t6-xtutor: X = the card's mana value (t6-ai: less improvise)
            g.player_mut(p).plan_tutor = Some(t);
            g.player_mut(p).plan_x = x;
            let r = act::perform(g, p, &Action::Cast { card: c, zone: None });
            g.player_mut(p).plan_tutor = None;
            g.player_mut(p).plan_x = None;
            r
        }
        Step::Land(c) => play_land_plan(g, p, c.0 as i64),
        Step::Go(i) => combos::attempt(g, p, i as i64),
    }
}

/// a play as the trace shows it
pub fn label(g: &Game, s: Step) -> String {
    match s {
        Step::Cast(c) => name(g, c).to_string(),
        Step::Tutor(c, t) if xtutor_rule(g, c).is_some() => {
            format!("{} for {} (X={})", name(g, c), name(g, t), g.db.get(t).cmc) // --- t6-xtutor
        }
        Step::Tutor(c, t) => format!("{} for {}", name(g, c), name(g, t)),
        Step::Land(c) => format!("play {}", name(g, c)),
        Step::Go(i) => format!("combo: {}", combos::audit_name(i)),
    }
}

/// a whole plan as the trace shows it
pub fn describe(g: &Game, plan: &[Step]) -> String {
    plan.iter().map(|&s| label(g, s)).collect::<Vec<_>>().join(" -> ")
}

// ------------------------------------------------------------------ the search
/// a position the search reached: the copy, the plays that led to it, and the cards p may use (those it saw)
struct Node {
    g: Game,
    steps: Vec<Step>,
    known: Vec<CardId>,
}

/// a copy of g for the planner: no look-ahead, nobody but p acts, its own budget of engine steps
fn copy(g: &mut Game, p: PlayerId) -> Game {
    let mut g2 = super::search::clone(g);
    g2.in_search = true;
    g2.plan_for = Some(p);
    g2.board_cap = None;
    g2.work_cap = g2.work + PLAY_WORK;
    g2
}

/// a copy of a planner copy (the log and audit are already gone)
fn copy_on(g: &Game) -> Game {
    let mut g2 = g.clone();
    g2.work_cap = g2.work + PLAY_WORK;
    g2
}

/// a fingerprint of p's side of the position: two orders of the same plays reach the same one
fn signature(g: &Game, p: PlayerId) -> u64 {
    use std::hash::{Hash, Hasher};
    let pl = g.player(p);
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let mut hand: Vec<u16> = pl.hand.iter().map(|c| c.0).collect();
    hand.sort_unstable();
    hand.hash(&mut h);
    let mut perms: Vec<(u16, bool)> =
        pl.perms.iter().filter_map(|&m| g.perm(m).cd.map(|c| (c.0, g.perm(m).tapped))).collect();
    perms.sort_unstable();
    perms.hash(&mut h);
    let mut lands: Vec<(u16, bool)> = pl.lands.iter().map(|&l| (g.perm(l).card().0, g.perm(l).tapped)).collect();
    lands.sort_unstable();
    lands.hash(&mut h);
    use crate::engine::pool::Kind;
    let f = |k| pl.mana.get(k);
    let fl = [Kind::W, Kind::U, Kind::B, Kind::R, Kind::G, Kind::C, Kind::Any].map(f);
    (fl[0], fl[1], fl[2], fl[3], fl[4], fl[5], fl[6], pl.mana.art(), pl.mana.spell()).hash(&mut h);
    known_top(g, p).iter().map(|c| c.0).collect::<Vec<_>>().hash(&mut h);
    (pl.life, pl.gy.len(), pl.library.len(), pl.treasures, pl.land_turn).hash(&mut h);
    h.finish()
}

/// the protection cards in p's hand (a counterspell, a protection spell, Silence / Orim's Chant)
fn protection(g: &Game, p: PlayerId) -> usize {
    g.player(p).hand.iter().filter(|&&c| crate::goldfish::protection_card(&g.db, c)).count()
}

/// the first line p reaches here with cards it knows: ready, affordable and cleared to go (`table`), or ready and
/// affordable only
fn reached(g: &Game, p: PlayerId, known: &[CardId], table: bool) -> Option<usize> {
    combos::plan_lines(g, p, table).into_iter().find(|(_, cards)| cards.iter().all(|c| known.contains(c))).map(|x| x.0)
}

/// Carry a planner copy to p's next turn, as `plan_next_turn` reads it: floating mana empties, p's lands and
/// permanents untap (not those that don't untap), summoning sickness ends, the card p knows is on top is drawn (no
/// other: the draws are unknown; none under Necropotence), a land from hand is played, and free mana artifacts in
/// hand (Lotus Petal, a Mox) are cast. Opponents' turns are not played. Returns the card drawn.
pub fn next_turn(g: &mut Game, p: PlayerId) -> Res<Option<CardId>> {
    use crate::engine::values::card_tag;
    for q in &mut g.players {
        q.mana.clear();
    }
    g.active = Some(p);
    g.step = TurnStep::Main1;
    g.round += 1;
    g.turn_round = g.round;
    let pl = g.player_mut(p);
    pl.turns += 1;
    pl.spells_this_turn = 0;
    pl.lands_played = 0;
    pl.yawg = false;
    pl.tapped_treasures = 0;
    crate::engine::turn::phase_in_for(g, p); // what is still phased out belongs to another player's untap step
    for l in g.player(p).lands.clone() {
        if !g.perm(l).phased {
            g.perm_mut(l).tapped = false;
        }
    }
    for m in g.player(p).perms.clone() {
        let keep = card_tag(g, m, Tag::Nountap);
        let x = g.perm_mut(m);
        if !keep && !x.phased {
            x.tapped = false;
        }
        x.sick = false;
    }
    crate::impls::kr_weaponry::end_expired(g); // a Thran Weaponry pump that ended in this forecast stays ended
    let mut drew = None;
    if !crate::engine::values::has(g, p, Tag::Necro) && !crate::cardcode::skip_draw(g, p) {
        let top = known_top(g, p);
        if let Some(&c) = top.last() {
            let pl = g.player_mut(p);
            pl.library.pop();
            pl.hand.push(c);
            drew = Some(c);
        }
    }
    crate::engine::turn::play_land(g, p)?;
    for c in g.player(p).hand.clone() {
        let d = g.db.get(c);
        let free = !d.creature && !d.land && (d.tags.has(Tag::Rock) || d.tag(Tag::Moxd) || d.tag(Tag::Chromemox));
        if !free || cost_of(g, p, c) != (0, String::new()) {
            continue;
        }
        if d.tag(Tag::Moxd) && !g.player(p).hand.iter().any(|&x| g.db.get(x).land) {
            continue;
        }
        if g.player(p).hand.contains(&c) {
            act::perform(g, p, &Action::Cast { card: c, zone: None })?;
        }
    }
    Ok(drew)
}

/// how far p's closest line is: the fewest piece groups p doesn't hold, over its deck's lines (`usize::MAX`: none)
pub fn distance(g: &Game, p: PlayerId) -> usize {
    combos::audit_lines(g, p)
        .into_iter()
        .map(|i| combos::audit_groups(i).iter().filter(|grp| !combos::group_held(g, p, grp)).count())
        .min()
        .unwrap_or(usize::MAX)
}

/// this position carried to p's next turn (`next_turn`): is a line ready and affordable with cards p knows, and how
/// far is the closest line (`distance`)
fn view_next(node: &Node, p: PlayerId) -> (bool, usize) {
    let mut g2 = copy_on(&node.g);
    let Ok(drew) = next_turn(&mut g2, p) else { return (false, usize::MAX) };
    if g2.over {
        return (false, usize::MAX);
    }
    let mut known = node.known.clone();
    known.extend(drew);
    (reached(&g2, p, &known, false).is_some(), distance(&g2, p))
}

/// what the search found: a plan that reaches a line this turn, else one that leaves a line ready next turn
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    pub this_turn: Option<Vec<Step>>,
    pub next_turn: Option<Vec<Step>>,
    /// the next-turn plan leaves no line ready, only the closest line nearer (`Settings::planner_progress`)
    pub closer: bool,
    /// passing already leaves a line ready next turn (no next-turn plan is needed)
    pub pass_ready: bool,
    /// copies played on
    pub nodes: usize,
    /// the search stopped at `MAX_NODES` copies, or with positions left at `MAX_DEPTH`
    pub node_cap: bool,
    pub depth_cap: bool,
    /// at the start: a line was ready and affordable but the table or the plan slot said wait (`go_ok`)
    pub go_waits: bool,
}

/// The search (see the module notes). `this_turn`: look for a line reached this turn first; `next`: then, if none, for
/// the play that leaves one ready next turn. `eot`: the end-of-turn window before p's turn (instants only, no line this
/// turn).
pub fn search(g: &mut Game, p: PlayerId, this_turn: bool, next: bool, eot: bool) -> Res<Found> {
    let root = copy(g, p);
    let mut known: Vec<CardId> = root.player(p).hand.clone();
    known.extend(root.player(p).cmds_in_zone());
    let mut found = Found::default();
    let mut seen = std::collections::HashSet::new();
    seen.insert(signature(&root, p));
    let mut level = vec![Node { g: root, steps: vec![], known }];
    let mut all: Vec<Node> = vec![];
    let this_turn = this_turn && !eot;
    found.go_waits = !eot
        && combos::plan_lines(&level[0].g, p, true).is_empty()
        && !combos::plan_lines(&level[0].g, p, false).is_empty();
    for depth in 0..=MAX_DEPTH {
        if this_turn {
            let mut best: Option<(usize, usize, usize, usize)> = None; // (protection, cards, node, line)
            for (k, n) in level.iter().enumerate() {
                if let Some(i) = reached(&n.g, p, &n.known, true) {
                    let key = (protection(&n.g, p), n.g.player(p).hand.len());
                    if best.is_none_or(|b| key > (b.0, b.1)) {
                        best = Some((key.0, key.1, k, i));
                    }
                }
            }
            if let Some((_, _, k, i)) = best {
                let mut steps = level[k].steps.clone();
                steps.push(Step::Go(i));
                found.this_turn = Some(steps);
                return Ok(found);
            }
        }
        if depth == MAX_DEPTH || found.nodes >= MAX_NODES {
            found.depth_cap |= depth == MAX_DEPTH && !level.is_empty();
            found.node_cap |= found.nodes >= MAX_NODES;
            all.append(&mut level);
            break;
        }
        let mut next_level = vec![];
        'expand: for n in &level {
            for s in plays(&n.g, p, &n.known, eot) {
                if found.nodes >= MAX_NODES {
                    found.node_cap = true;
                    break 'expand;
                }
                found.nodes += 1;
                let mut g2 = copy_on(&n.g);
                let ok = matches!(perform(&mut g2, p, s), Ok(true));
                if !ok || g2.over || !g2.player(p).alive {
                    continue;
                }
                if !seen.insert(signature(&g2, p)) {
                    continue;
                }
                let mut steps = n.steps.clone();
                steps.push(s);
                let mut known = n.known.clone();
                if let Step::Tutor(_, t) = s {
                    known.push(t);
                }
                next_level.push(Node { g: g2, steps, known });
            }
        }
        all.append(&mut level);
        if next_level.is_empty() {
            break;
        }
        level = next_level;
    }
    if !next || all.is_empty() {
        return Ok(found);
    }
    let (ready0, dist0) = view_next(&all[0], p);
    if ready0 {
        found.pass_ready = true;
        return Ok(found); // passing already leaves a line ready next turn
    }
    // the plans that leave a line ready next turn, by protection kept, then cards left; else (`Settings::
    // planner_progress`) the tutor plans that bring the closest line nearer, nearest first, then by the same keys.
    // BFS order: an earlier (shorter) plan wins the ties
    let progress = g.settings.planner_progress;
    let mut best: Option<((bool, usize, usize, usize), usize)> = None;
    for (k, n) in all.iter().enumerate().skip(1) {
        // --- t6-ai: a tutor the deck holds as a finisher (Finale) is never spent only to come closer
        let tutored = n.steps.iter().any(|s| matches!(s, Step::Tutor(..)))
            && !n.steps.iter().any(|s| matches!(s, Step::Tutor(c, _) if crate::impls::t6_plans::prio(&n.g, p, *c).is_some_and(|x| x <= 0.0)));
        let (ready, dist) = view_next(n, p);
        if !ready && !(progress && tutored && dist < dist0) {
            continue;
        }
        let near = if ready { usize::MAX } else { usize::MAX - dist };
        let key = (ready, near, protection(&n.g, p), n.g.player(p).hand.len());
        if best.is_none_or(|b| key > b.0) {
            best = Some((key, k));
        }
    }
    found.next_turn = best.map(|b| all[b.1].steps.clone());
    found.closer = best.is_some_and(|b| !b.0.0);
    Ok(found)
}

/// the shortest plan that reaches a line this turn (its last play is `Step::Go`), if any
pub fn plan_this_turn(g: &mut Game, p: PlayerId) -> Res<Option<Vec<Step>>> {
    Ok(search(g, p, true, false, false)?.this_turn)
}

/// the plan this turn that leaves a line ready next turn, when nothing reaches one this turn and passing doesn't
/// (`eot`: in the end-of-turn window before p's turn)
pub fn plan_next_turn(g: &mut Game, p: PlayerId, eot: bool) -> Res<Option<Vec<Step>>> {
    Ok(search(g, p, false, true, eot)?.next_turn)
}

/// an instant tutor: in the main phase a next-turn plan that starts with one keeps its mana for the end-of-turn
/// window instead (nothing is gained by casting it now)
fn instant_tutor(g: &Game, s: Step) -> Option<CardId> {
    match s {
        Step::Tutor(c, _) if g.db.get(c).instant => Some(c),
        _ => None,
    }
}

/// the planner's decision at a main-phase decision of p's (`brain::main`)
pub fn decide(g: &mut Game, p: PlayerId) -> Res<Decision> {
    let f = search(g, p, true, true, false)?;
    count(g, p, &f, false);
    if f.this_turn.is_some() || f.next_turn.as_ref().is_some_and(|v| !v.is_empty()) {
        let hold = crate::impls::t6_plans::hold_up(g, p).is_some_and(|x| x > 0.0);
        if hold {
            bump(g, p, "plan|over_hold_up"); // the plan slot asks to pass with the mana up; the plan plays anyway
        }
    }
    if let Some(plan) = f.this_turn {
        return Ok(Decision::Play { step: plan[0], plan, why: WINS });
    }
    let Some(plan) = f.next_turn.filter(|v| !v.is_empty()) else { return Ok(Decision::None) };
    if let Some(t) = instant_tutor(g, plan[0]) {
        return Ok(Decision::Reserve { tutor: t, plan });
    }
    Ok(Decision::Play { step: plan[0], plan, why: if f.closer { CLOSER } else { READY } })
}

/// one planner counter of p's (`plan|...` stats: the goldfish report lists them; no play reads them)
pub fn bump(g: &mut Game, p: PlayerId, k: crate::sym::Sym) {
    g.player_mut(p).stat(k, 1);
}

/// the counters of one planner call (main phase, or the end-of-turn window)
fn count(g: &mut Game, p: PlayerId, f: &Found, eot: bool) {
    let k = |main: crate::sym::Sym, e: crate::sym::Sym| if eot { e } else { main };
    bump(g, p, k("plan|calls", "plan|eot_calls"));
    if f.this_turn.is_some() {
        bump(g, p, "plan|this_turn_found");
    } else if f.next_turn.as_ref().is_some_and(|v| !v.is_empty()) {
        bump(g, p, k("plan|next_turn_found", "plan|eot_next_turn_found"));
    } else if f.pass_ready {
        bump(g, p, k("plan|none_pass_ready", "plan|eot_none_pass_ready"));
    } else {
        bump(g, p, k("plan|none", "plan|eot_none"));
    }
    if f.node_cap {
        bump(g, p, k("plan|cap_nodes", "plan|eot_cap_nodes"));
    }
    if f.depth_cap {
        bump(g, p, k("plan|cap_depth", "plan|eot_cap_depth"));
    }
    if f.go_waits {
        bump(g, p, k("plan|go_ok_waits", "plan|eot_go_ok_waits"));
    }
    if slot_holds(g, p) {
        bump(g, p, k("plan|slot_holds", "plan|eot_slot_holds"));
    }
}

/// the plan slot keeps a tutor, a mana card or a piece in p's hand (or a commander piece in the command zone) now
fn slot_holds(g: &Game, p: PlayerId) -> bool {
    let pl = g.player(p);
    pl.hand.iter().copied().chain(pl.cmds_in_zone()).any(|c| {
        let useful = tutor_rule(g, c).is_some()
            || mana_card(g, p, c)
            || combos::audit_lines(g, p)
                .into_iter()
                .any(|i| combos::audit_groups(i).iter().any(|grp| grp.contains(&name(g, c))));
        useful && crate::impls::t6_plans::prio(g, p, c).is_some_and(|x| x <= 0.0)
    })
}

/// why a plan is made, as the trace says it
pub const WINS: &str = "wins this turn";
pub const READY: &str = "ready next turn";
pub const CLOSER: &str = "a line nearer next turn";

/// the planner's play in the end-of-turn window before p's turn: the first play of a plan that leaves a line ready
/// next turn, or nearer (an instant tutor, or the instant ritual that pays for it)
pub fn eot_play(g: &mut Game, p: PlayerId) -> Res<Option<(Step, Vec<Step>, &'static str)>> {
    let f = search(g, p, false, true, true)?;
    count(g, p, &f, true);
    let Some(plan) = f.next_turn.filter(|v| !v.is_empty()) else { return Ok(None) };
    Ok(Some((plan[0], plan, if f.closer { CLOSER } else { READY })))
}

/// The position the reserved tutor is really cast in (`plays` with `eot`, in the end-of-turn window before p's next turn),
/// made from a planner copy `w` of the position after p's play: the seat before p is the active one (Defense Grid taxes a
/// spell cast on another player's turn), and it is the next round, so no spell p cast this turn counts any more
/// (Damping Sphere's count starts again). Every pool is empty, as `turn::step_start` empties them at the start of every
/// turn (mana floating now is gone), and every other seat has untapped (a tapped Trinisphere applies again); p's own
/// permanents stay as they are, p untaps on its own turn, after the window. What the other seats do before then is not
/// played: nobody but p acts.
fn window_of(mut w: Game, p: PlayerId) -> Game {
    use crate::engine::values::card_tag;
    w.round += 1;
    if let Some(q) = w.after(p).filter(|&q| w.player(q).alive).last() {
        w.active = Some(q);
        // q's turn began in this round when its seat comes before p's, else in the one before (as in `run_rounds`)
        w.turn_round = if q.0 < p.0 { w.round } else { w.round - 1 };
    }
    w.player_mut(p).turn_casts = None;
    for q in &mut w.players {
        q.mana.clear();
        q.pool.art = 0;
        q.pool.spell = 0;
    }
    for q in w.after(p).collect::<Vec<_>>() {
        for l in w.player(q).lands.clone() {
            if !w.perm(l).phased {
                w.perm_mut(l).tapped = false;
            }
        }
        for m in w.player(q).perms.clone() {
            let keep = card_tag(&w, m, Tag::Nountap);
            if !keep && !w.perm(m).phased {
                w.perm_mut(m).tapped = false;
            }
        }
        w.player_mut(q).tapped_treasures = 0;
    }
    crate::impls::kr_weaponry::end_expired(&mut w); // a Thran Weaponry pump that ended in this forecast stays ended
    w
}

/// The main phase keeps the reserved tutor's mana up: an option is dropped when the tutor can't be paid for after it,
/// priced in the window where it is cast (`window_of`), and the tutor itself is not cast now (the end-of-turn window
/// casts it, for the planner's card). Every play, a cast of any card included, is made on a copy and the tutor is priced
/// on the window copy of that position, so what the play brings is seen: a reducer, a tax, a rock, an untapped land, a
/// sacrificed source, a removed tax piece. Mana a ritual floats is gone by the window and is not counted.
pub fn reserve(
    g: &mut Game,
    p: PlayerId,
    tutor: CardId,
    x: u32,
    opts: Vec<crate::hooks::Opt>,
) -> Vec<crate::hooks::Opt> {
    // --- t6-xtutor: an X tutor also keeps its X (`tutor_x`; 0 for any other), priced through the cost pipeline
    let price = |g: &Game| if x == 0 { cost_of(g, p, tutor) } else { cost_of_x(g, p, tutor, x as i32) };
    let mut out = vec![];
    for o in opts {
        let keep = match &o.act {
            None => true,
            Some(Action::Cast { card, .. }) if *card == tutor => false,
            Some(a) => {
                let mut g2 = copy(g, p);
                matches!(act::perform(&mut g2, p, a), Ok(true)) && g2.player(p).hand.contains(&tutor) && {
                    // the tutor is priced where it will be cast: in the window after the play
                    let w = window_of(g2, p);
                    let (tg, tp) = price(&w);
                    can_pay_spell(&w, p, tutor, tg, &tp, false)
                }
            }
        };
        if keep {
            out.push(o);
        }
    }
    out
}

// ------------------------------------------------------------------ the land drop
/// play land `c` from p's hand, and when it is a fetch land that cracks, fetch `t` (the planner's land drop)
pub fn play_land_for(g: &mut Game, p: PlayerId, c: CardId, t: Option<CardId>) -> Res {
    let pl = g.player_mut(p);
    let Some(i) = pl.hand.iter().position(|&x| x == c) else { return Ok(()) };
    pl.hand.remove(i);
    pl.plan_tutor = t;
    crate::engine::zones::played_from_hand(g, p, c); // an exiled copy held in the hand is the one played
    let r = crate::engine::turn::play_land_card(g, p, c, "plays");
    g.player_mut(p).plan_tutor = None;
    r
}

/// how good a position is for the plan, for the land drop: a line reached this turn (the shorter plan first), else one
/// ready next turn, else the closest line nearer next turn
fn land_score(g: &mut Game, p: PlayerId) -> Res<(u8, usize)> {
    let f = search(g, p, true, true, false)?;
    Ok(match (&f.this_turn, &f.next_turn) {
        (Some(v), _) => (3, usize::MAX - v.len()),
        _ if f.pass_ready => (2, usize::MAX),
        (_, Some(v)) if !f.closer => (2, usize::MAX - v.len()),
        (_, Some(_)) => (1, 0),
        _ => (0, 0),
    })
}

/// How many of the coloured pips of p's closest line (`distance`; the cheapest card of each piece group, its loop
/// mana too) p's lands can make, one pip a land: the colours the line will need, which the usual land choice (the most
/// new colours) doesn't read. A fetch land that found Badlands for a deck whose next line is Thassa's Oracle (UU) and
/// Demonic Consultation (B) left it on one blue source for turns.
fn line_colours(g: &Game, p: PlayerId) -> usize {
    let lines = combos::audit_lines(g, p);
    let dist = |i: usize| combos::audit_groups(i).iter().filter(|grp| !combos::group_held(g, p, grp)).count();
    let Some(&i) = lines.iter().min_by_key(|&&i| dist(i)) else { return 0 };
    let mut pips: Vec<char> = combos::audit_loop_pips(i).chars().collect();
    for grp in combos::audit_groups(i) {
        let cheapest =
            grp.iter().filter_map(|n| g.db.id(n)).filter(|&c| !g.db.get(c).land).min_by_key(|&c| g.db.get(c).cmc);
        if let Some(c) = cheapest {
            pips.extend(g.db.get(c).pips.chars().filter(|ch| "WUBRG".contains(*ch)));
        }
    }
    let mut lands: Vec<crate::cards::Colors> = g
        .player(p)
        .lands
        .iter()
        .filter(|&&l| g.perm(l).on_bf)
        .map(|&l| crate::engine::mana::land_colors_added(g, p, l))
        .collect();
    // the scarcest colour first, each pip from a land that makes the fewest colours
    pips.sort_by_key(|&ch| lands.iter().filter(|c| c.has(ch)).count());
    let mut n = 0;
    for ch in pips {
        let pick = (0..lands.len()).filter(|&k| lands[k].has(ch)).min_by_key(|&k| lands[k].count());
        if let Some(k) = pick {
            lands.remove(k);
            n += 1;
        }
    }
    n
}

/// The planner's land drop at the start of p's turn: each land in hand (each land a fetch land can find, for a fetch
/// land) is played on a copy and the plan read from there (`land_score`). None when the usual choice
/// (`turn::play_land`) scores as well as the best, or there is no choice: the usual choice stands.
pub fn choose_land(g: &mut Game, p: PlayerId) -> Res<Option<(CardId, Option<CardId>)>> {
    let options = land_options(g, p);
    if options.len() < 2 {
        return Ok(None);
    }
    bump(g, p, "plan|land_choices");
    let (_, best) = land_best(g, p, &options)?;
    if let Some((_, (c, t))) = best {
        bump(g, p, "plan|land_changed");
        let what = t.map_or(String::new(), |t| format!(" for {}", name(g, t)));
        crate::glog!(
            g,
            "      [{} plays {}{} [plan: the land drop the plan wants]]",
            g.player(p).name,
            name(g, c),
            what
        );
    }
    Ok(best.map(|b| b.1))
}

/// how far the plan gets after a land drop (`land_score`), then the closest line's coloured pips the lands make
type LandPos = ((u8, usize), usize);

/// the land drops to try: each land in hand once (Glacial Chasm aside), and for a fetch land each land it can find
fn land_options(g: &Game, p: PlayerId) -> Vec<(CardId, Option<CardId>)> {
    let pl = g.player(p);
    let mut lands: Vec<CardId> = vec![];
    for &c in &pl.hand {
        let d = g.db.get(c);
        if d.land && !d.tag(Tag::Chasm) && !lands.iter().any(|&x| name(g, x) == &*d.name) {
            lands.push(c);
        }
    }
    let mut options: Vec<(CardId, Option<CardId>)> = vec![];
    for &c in &lands {
        let fetch = g.db.get(c).tag(Tag::F).then(|| crate::engine::turn::true_fetch(name(g, c))).flatten();
        match fetch.filter(|k| *k != "basic") {
            Some(k) => {
                let ts = crate::cards::Colors::from_letters(k);
                let mut seen: Vec<&str> = vec![];
                for x in crate::engine::zones::searchable(g, p) {
                    let d = g.db.get(x);
                    if d.land && d.land_types.intersects(ts) && !seen.contains(&&*d.name) {
                        seen.push(&d.name);
                        options.push((c, Some(x)));
                    }
                }
                if seen.is_empty() {
                    options.push((c, None));
                }
            }
            None => options.push((c, None)),
        }
    }
    options
}

/// the usual choice's position (the bar) and the best option that beats it
#[allow(clippy::type_complexity)]
fn land_best(
    g: &mut Game,
    p: PlayerId,
    options: &[(CardId, Option<CardId>)],
) -> Res<(LandPos, Option<(LandPos, (CardId, Option<CardId>))>)> {
    let main1 = |g2: &mut Game| {
        g2.step = TurnStep::Main1;
        g2.active = Some(p);
    };
    // the usual choice, made on a copy (its own random numbers): its score is the bar to beat
    let mut d = copy(g, p);
    crate::engine::turn::play_land(&mut d, p)?;
    main1(&mut d);
    let bar = (land_score(&mut d, p)?, line_colours(&d, p));
    let mut best: Option<(LandPos, (CardId, Option<CardId>))> = None;
    for &(c, t) in options {
        let mut g2 = copy(g, p);
        if play_land_for(&mut g2, p, c, t).is_err() || g2.over {
            continue;
        }
        main1(&mut g2);
        let s = (land_score(&mut g2, p)?, line_colours(&g2, p));
        if s > bar && best.is_none_or(|b| s > b.0) {
            best = Some((s, (c, t)));
        }
    }
    Ok((bar, best))
}

/// practice mode's hint: the land the planner plays instead of the usual choice, the land a fetch land finds, and
/// why (None: the usual choice stands). Asked on a copy; the same reading as `choose_land`
pub fn land_plan_why(g: &mut Game, p: PlayerId) -> Res<Option<(CardId, Option<CardId>, String)>> {
    let options = land_options(g, p);
    if options.len() < 2 {
        return Ok(None);
    }
    let (bar, best) = land_best(g, p, &options)?;
    let Some((s, (c, t))) = best else { return Ok(None) };
    let reach = |x: LandPos| match x.0 {
        (3, _) => "a win line goes off this turn",
        (2, usize::MAX) => "a win line is ready to go",
        (2, _) => "a win line is ready next turn",
        (1, _) => "a finishing line is ready next turn",
        _ => "no win line is close",
    };
    let steps = |x: LandPos| usize::MAX - x.0.1;
    let why = if s.0.0 > bar.0.0 {
        format!("the plan: with it {}; with the usual pick, {}", reach(s), reach(bar))
    } else if s.0 > bar.0 {
        format!("the plan: a shorter win line ({} steps, against {} with the usual pick)", steps(s), steps(bar))
    } else {
        format!(
            "the plan: your lands then make {} of the coloured mana your closest win line needs, against {} with the usual pick",
            s.1, bar.1
        )
    };
    Ok(Some((c, t, why)))
}

/// the plays the planner offers where a price decides: a creature X tutor at X = its target's mana value (priced by
/// `cost_of_x`, so a reducer applies to its X), a tutor's own extra mana (Transmute Artifact, no reducer touches it) and
/// a commander from the command zone (`cost_of` has its tax already)
#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::*;

    const P0: PlayerId = PlayerId(0);

    /// seat 0 is `key`; the other seats are inert goldfish (empty hand, a library of Wastes); p0's hand is empty and its
    /// library is Islands, as the plan tests build their positions
    fn goldfish(key: &str) -> Game {
        let mut g = table(&[key, "kraum-tymna-blue-breach-midrange", "dack-fayden-white-stax"]);
        for i in 1..3 {
            let wastes: Vec<_> = (0..60).map(|_| card(&g, "Wastes")).collect();
            let pl = g.player_mut(PlayerId(i));
            pl.key = crate::sym::intern(&format!("goldfish-{}", i + 1));
            pl.hand.clear();
            pl.library = wastes;
        }
        let lib: Vec<_> = (0..40).map(|_| card(&g, "Island")).collect();
        let pl = g.player_mut(P0);
        pl.hand.clear();
        pl.library = lib;
        pl.turns = 5;
        g.round = 6;
        g.turn_round = 6;
        g.active = Some(P0);
        g.step = TurnStep::Main1;
        g
    }

    fn offers(g: &Game, s: Step) -> bool {
        let known = g.player(P0).hand.clone();
        plays(g, P0, &known, false).contains(&s)
    }

    /// Kinnan's seat with Kinnan out and Basalt Monolith tapped (it makes no mana), `forests` Forests, `tutor` in hand,
    /// Thrasios (the line's piece, mana value 2) in the library; `medallion` puts an Emerald Medallion out
    fn zenith_table(forests: usize, medallion: bool) -> (Game, Step) {
        let mut g = goldfish("kinnan-bonder-mana-combo");
        perm(&mut g, P0, "Kinnan, Bonder Prodigy");
        let m = perm(&mut g, P0, "Basalt Monolith");
        g.perm_mut(m).tapped = true;
        if medallion {
            perm(&mut g, P0, "Emerald Medallion");
        }
        lands(&mut g, P0, "Forest", forests, false);
        let gsz = hand(&mut g, P0, &["Green Sun's Zenith"])[0];
        let thr = card(&g, "Thrasios, Triton Hero");
        g.player_mut(P0).library.insert(0, thr);
        (g, Step::Tutor(gsz, thr))
    }

    #[test]
    fn a_creature_x_tutor_is_priced_by_cost_of_x_so_a_reducer_applies_to_its_x() {
        // {X}{G} at X = 2: three mana; with an Emerald Medallion (green spells cost {1} less) two
        let (g, s) = zenith_table(2, false);
        assert_eq!(tutor_x(&g, s), 2);
        assert!(!offers(&g, s), "two Forests do not pay {{2}}{{G}}");
        let (g, s) = zenith_table(3, false);
        assert!(offers(&g, s), "three do");
        let (g, s) = zenith_table(2, true);
        assert!(offers(&g, s), "two do with the Medallion: its {{1}} comes off the generic part that includes X");
        let (g, s) = zenith_table(1, true);
        assert!(!offers(&g, s), "one does not");
    }

    /// Kinnan's seat with a tapped Sol Ring out, Transmute Artifact in hand for Basalt Monolith (mana value 3, a Sol Ring
    /// sacrificed: {2} extra), `islands` Islands, and a Goblin Electromancer (instants and sorceries cost {1}
    /// less)
    fn transmute_table(islands: usize) -> (Game, Step) {
        let mut g = goldfish("kinnan-bonder-mana-combo");
        perm(&mut g, P0, "Kinnan, Bonder Prodigy");
        let ring = perm(&mut g, P0, "Sol Ring");
        g.perm_mut(ring).tapped = true; // (the artifact to sacrifice, not a source of mana)
        perm(&mut g, P0, "Goblin Electromancer");
        lands(&mut g, P0, "Island", islands, false);
        let ta = hand(&mut g, P0, &["Transmute Artifact"])[0];
        let mono = card(&g, "Basalt Monolith");
        g.player_mut(P0).library.insert(0, mono);
        (g, Step::Tutor(ta, mono))
    }

    #[test]
    fn a_tutors_extra_mana_is_paid_in_full_under_a_reducer() {
        // {U}{U} and {2} for the artifact put onto the battlefield: four mana. The Electromancer cannot take {1} off the
        // {2}: it is paid as the spell resolves, not as part of its cost (and {U}{U} has no generic part to reduce)
        let (g, s) = transmute_table(3);
        assert!(!offers(&g, s), "three Islands do not pay it");
        let (g, s) = transmute_table(4);
        assert!(offers(&g, s), "four do");
    }

    /// Kraum and Tymna's seat with Diabolic Intent (it sacrifices a creature) in hand, no creature out and `scrublands`
    /// Scrublands: a commander is the creature the planner casts as fodder. Tymna the Weaver ({1}{W}{B}) is in the
    /// command zone with a commander tax of `tax`
    fn fodder_table(scrublands: usize, tax: u32) -> (Game, Step) {
        let mut g = goldfish("kraum-tymna-blue-breach-midrange");
        let tymna = card(&g, "Tymna the Weaver");
        if g.player(P0).cmd == tymna {
            g.player_mut(P0).tax = tax;
        } else {
            g.player_mut(P0).tax2 = tax;
        }
        lands(&mut g, P0, "Scrubland", scrublands, false);
        hand(&mut g, P0, &["Diabolic Intent"]);
        (g, Step::Cast(tymna))
    }

    #[test]
    fn a_commander_from_the_command_zone_costs_cost_of_and_no_more() {
        // {1}{W}{B} and a tax of {2}: five mana, `cost_of` counts the tax (the planner added it a second time)
        let (g, s) = fodder_table(4, 2);
        assert!(!offers(&g, s), "four do not pay {{3}}{{W}}{{B}}");
        let (g, s) = fodder_table(5, 2);
        assert_eq!(crate::engine::mana::cost_of(&g, P0, card(&g, "Tymna the Weaver")), (3, "WB".into()));
        assert!(offers(&g, s), "five do");
    }
}
