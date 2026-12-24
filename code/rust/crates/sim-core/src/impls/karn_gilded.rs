//! Karn, Gilded Guardian ({2/W}{2/U}{2/B}{2/R}{2/G}, Legendary Artifact Creature - Golem 5/5, vigilance, trample). Oracle
//! (data/scryfall_cache.json): "When Karn enters, draw a card for each color among other artifacts you control." Not
//! Karn, Legacy Reforged (karn.rs, karn_cards.rs, karn_engines.rs).
//!
//! The body and the cost are the card's data ({2/X} symbols: `engine::hybrid`; the override block in
//! data/card_overrides.toml carries no cost, so `cardinfo::hybrid` keeps them). The enter trigger is card code:
//!
//! - **A triggered ability that uses the stack** (a hook not marked at once), so an opponent's Elesh Norn blanks it, Gandalf
//!   the White and your own Elesh Norn add triggers (each instance counts at its own resolution), and the table may
//!   respond (a person is asked nothing: there is no choice to make). The model is `impls/dockside.rs`.
//! - **The count is taken at resolution** (CR 608.2h): a response that removes or adds an artifact changes it. It is the
//!   number of colours in the union of the colours of the artifacts the controller has then (`chars::colors`, so a
//!   Transguild Courier is five, Leyline of the Guildpact's owner's artifacts are five, a copy keeps the copied card's
//!   colours, a token its token colour), not the number of artifacts: two red artifacts are one colour. Karn himself is
//!   not counted ("other"), nor are phased-out permanents or face-down ones (a 2/2 with no types, CR 708.2). The
//!   Treasure, Food, Clue and Blood tokens are counters on the player in this engine and are colourless anyway. A count of
//!   0 draws nothing. A Cursed Mirror that copies Karn is a Karn too: it counts the original (it is another
//!   artifact), and the legend rule keeps one of them.
//!
//! AI (PROVISIONAL, never tuned by a sim; no plan row is added): the cast priority below, read by the generic cast logic.
//! A 5/5 vigilance trample body is worth casting with no draw, and each colour among the controller's artifacts adds to it.
//!
//! Blinking him (E4): `reenter_bonus` is what re-entering is worth to the AI, read at the top of every blink chooser
//! (`t2::blink_value`, `common::blink_worth`, `mine::blink_worth`, the Cloudshift DSL blink, Flickerwisp's `wisp_worth`) and
//! by the protection pool. It returns None for every permanent that is not p's own Karn card (so every other card, deck and
//! copy of Karn keeps today's value), Some(0.0) when a blink gains nothing (no colour, an opposing Elesh Norn, Doomsday's
//! pile is being played) and Some(negative) when it is harmful (it would deck p: `DECKING`; a stolen Karn goes back to his
//! owner, who draws: `STOLEN`). The value replaces the generic "has an enters hook" value (it is not added to it):
//! `PER_CARD` for each card that stays in hand and `PER_DISCARD` for each one that would be discarded at the cleanup step
//! (only when the draw is at p's own end step and p has a maximum hand size). The draws are counted before the blink, with
//! `enters_trigger_times` (Gandalf, a Norn of p's own double it, an opposing one blanks it). The guard leaves
//! `LIBRARY_FLOOR` cards in the library, except in p's own main phase with Thassa's Oracle castable in hand and the draws
//! no larger than the library, and the library within the Oracle's reach: the draw then does not lose first (`oracle_prio`
//! casts the Oracle once the library is that low). An outlet on the battlefield (Laboratory Maniac or Jace, Wielder of Mysteries:
//! `repl::labman`, live, not phased out, abilities on) lifts the guard: a draw from an empty library wins instead of losing,
//! so a blink or a copy whose draws outnumber the library is worth `WIN`, and one that leaves a few cards is worth its cards.
//! Karn's own cast has the same guard (`karn_prio`): no outlet, no Oracle line and a library no larger than his draw (counted
//! by entering him on an unopposed copy of the game, so the trigger count is the real dispatch's, Roaming Throne's extra
//! included; run only when the library is within the bound his own trigger gets from the board plus an allowance for each
//! other entry listener of the player's, and failing closed), and the AI does not cast him.
//!
//! A Cursed Mirror or Metamorph may copy him (a blinked copy returns as its own card). Limits: the AI does not cast him
//! at instant speed under Gandalf; the Oracle exception is only for p's own main phase (at an end step the next draw comes
//! before any Oracle can be cast); an opponent's Flickerwisp on him still sends him to the command zone.

use crate::cards::{CardDb, Colors, Types};
use crate::engine::chars::{card_types, colors};
use crate::engine::zones::draw;
use crate::flow::Res;
use crate::hooks::{Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, Step};

pub const KARN_GILDED: &str = "Karn, Gilded Guardian";

/// PROVISIONAL: the priority (0-90 scale of `ai::decks::deck_prio`) with no coloured artifact to count: the body alone
const PRIO_BASE: i32 = 40;
/// PROVISIONAL: what each colour among the controller's artifacts adds (five colours: 80)
const PRIO_STEP: i32 = 8;

/// is the permanent an artifact now (a card's type, an artifact token, Liquimetal Torque's mark)? Face-down ones are
/// not: they have no types. The same test as `impls/dockside.rs`.
fn artifact(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    card_types(g, m).has(Types::ARTIFACT) || crate::impls::t5::is_artifact(g, m) || x.ttypes.contains(&"artifact")
}

/// the colours among the artifacts `o` controls now, leaving out `karn` (None: no permanent of Karn's, as when the AI
/// values the card in hand). Phased-out and face-down permanents are not counted.
fn colour_set(g: &Game, o: PlayerId, karn: Option<PermId>) -> Colors {
    let q = g.player(o);
    let mut seen: Vec<PermId> = Vec::with_capacity(q.perms.len() + q.lands.len());
    let mut all = Colors::NONE;
    for &m in q.perms.iter().chain(q.lands.iter()) {
        if Some(m) == karn || seen.contains(&m) {
            continue; // an animated land can sit in both lists
        }
        seen.push(m);
        let x = g.perm(m);
        if !x.on_bf || x.phased || x.data.truthy(DataKey::Facedown) {
            continue;
        }
        if artifact(g, m) {
            all = all.union(colors(g, m));
        }
    }
    all
}

/// "a card for each color among other artifacts you control": the number of colours among the artifacts `o` controls
/// other than the permanent `karn`, as the game is now (0 to 5).
pub fn colours_among_other_artifacts(g: &Game, o: PlayerId, karn: PermId) -> u32 {
    colour_set(g, o, Some(karn)).count()
}

/// "When Karn enters, draw a card for each color among other artifacts you control." The trigger goes on the stack (the
/// table may respond, Elesh Norn blanks it, Gandalf and your Norn repeat it); the colours are counted as it resolves.
fn karn_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = crate::engine::hooks::trigger_controller(g, src);
    if !crate::engine::stack::trigger_window(
        g,
        o,
        Some(src),
        "draw a card for each color among other artifacts",
        Some(3.0),
    )? {
        return Ok(()); // countered
    }
    let n = colours_among_other_artifacts(g, o, src);
    crate::glog!(g, "  Karn, Gilded Guardian: {} colours among the other artifacts", n);
    draw(g, o, n, false)
}

/// cards that must stay in the library after the draws (more would leave the next draw step with too little margin)
pub const LIBRARY_FLOOR: usize = 3;
/// the value of a blink that would deck p: far below any gain
pub const DECKING: f64 = -20.0;
/// the value of a draw that wins: an outlet on the battlefield and more cards to draw than the library holds
pub const WIN: f64 = 20.0;
/// the value of blinking a Karn p controls but does not own: he returns to his owner, who draws
pub const STOLEN: f64 = -5.0;
/// what a card that stays in hand is worth (`mine::etb_value`'s Draw rate)
pub const PER_CARD: f64 = 1.5;
/// what a card that would be discarded at the cleanup step is worth (the worst card is thrown away, but it was a choice)
pub const PER_DISCARD: f64 = 0.25;
/// cards in hand p keeps at the cleanup step
const HAND_SIZE: usize = 7;

/// what blinking p's permanent `m` is worth to p's AI when it is p's own Karn (by the physical card, so a copy of Karn is
/// not one), None when it is not (the caller keeps its own value): see the module doc for the three-way result.
/// `own_end_step`: the draw lands in p's own end step, before the cleanup step's discard. Reads the game only (no RNG).
pub fn reenter_bonus(g: &Game, p: PlayerId, m: PermId, own_end_step: bool) -> Option<f64> {
    reenter_with_room(g, p, m, || {
        (own_end_step && !crate::engine::turn::no_max_hand(g, p))
            .then(|| HAND_SIZE.saturating_sub(crate::engine::values::hand_proper(g, p).len()))
    })
}

/// `reenter_bonus` with the hand room given by the caller (asked only when the draw is counted): how many of the new cards
/// stay in hand, None for all of them. The Fire Crystal's copy values the blinks of the real Karn (Restoration Angel's,
/// Flickerwisp's) with `copy_room`, the cards arriving before p's turn, not at its end step.
pub fn reenter_with_room(g: &Game, p: PlayerId, m: PermId, room: impl FnOnce() -> Option<usize>) -> Option<f64> {
    let x = g.perm(m);
    if x.token || x.owner != p {
        return None;
    }
    let (cd, card) = (x.cd?, x.phys.or(x.cd)?);
    if &*g.db.get(cd).name != KARN_GILDED || &*g.db.get(card).name != KARN_GILDED {
        return None;
    }
    if x.orig != p {
        return Some(STOLEN);
    }
    let n = colours_among_other_artifacts(g, p, m) as usize
        * crate::engine::hooks::enters_trigger_times(g, p, None, Some(m)) as usize;
    if n == 0 {
        return Some(0.0);
    }
    Some(draw_worth(g, p, n, room()))
}

/// the worth of `n` draws to p now (the tail of `reenter_bonus`, shared with `copy_draw_value`): `DECKING` if they leave
/// the library at or under `LIBRARY_FLOOR` (the Oracle exception as in `oracle_covers`; also under a Doomsday pile: a
/// draw that takes the pile down to the floor is no protection), 0 under a Doomsday pile, else `PER_CARD` for each card
/// that stays in hand and `PER_DISCARD` for each one discarded at the cleanup step. `room`: how many of the cards stay
/// (None: all of them)
fn draw_worth(g: &Game, p: PlayerId, n: usize, room: Option<usize>) -> f64 {
    let library = g.player(p).library.len();
    if crate::engine::repl::labman(g, p) {
        // an outlet: the draw from an empty library wins, so the floor does not apply (the Oracle exception is not needed)
        if n > library {
            return WIN;
        }
    } else if library <= n + LIBRARY_FLOOR && !oracle_covers(g, p, n, library) {
        return DECKING;
    }
    if crate::impls::doomsday::active(g, p) {
        return 0.0; // the pile is planned: the choosers never blink him for it
    }
    let kept = room.map_or(n, |r| n.min(r));
    PER_CARD * kept as f64 + PER_DISCARD * (n - kept) as f64
}

/// PROVISIONAL: cards of a copy's draw that p can plausibly play in the turn that follows, beyond the empty places in its
/// hand: the new cards arrive before p's turn, and what is still in hand at that turn's cleanup is discarded to seven
pub const COPY_PLAYABLE: usize = 2;

/// a token copy of Karn entering (The Fire Crystal): its trigger draws a card for each colour among the other artifacts,
/// and the real Karn is one of them (all five colours), so it counts every colour among p's artifacts as they are now,
/// times the instances of the trigger (`enters_trigger_times`: 0 under an opposing Elesh Norn). The cards come before
/// p's turn, but p's cleanup discard still applies: the first `HAND_SIZE - hand + COPY_PLAYABLE` cards are worth
/// `PER_CARD` and the rest `PER_DISCARD`, unless p has no maximum hand size. `karn` is the permanent the copy stands in
/// for. Reads the game only.
pub fn copy_draw_value(g: &Game, p: PlayerId, karn: PermId) -> f64 {
    let n = colour_set(g, p, None).count() as usize
        * crate::engine::hooks::enters_trigger_times(g, p, None, Some(karn)) as usize;
    if n == 0 { 0.0 } else { draw_worth(g, p, n, copy_room(g, p)) }
}

/// how many new cards p's hand keeps in value after a copy's draw (None: no maximum hand size)
pub fn copy_room(g: &Game, p: PlayerId) -> Option<usize> {
    (!crate::engine::turn::no_max_hand(g, p))
        .then(|| HAND_SIZE.saturating_sub(crate::engine::values::hand_proper(g, p).len()) + COPY_PLAYABLE)
}

/// `reenter_bonus` with the timing read from the game: the draw is in p's own end step now
pub fn reenter_now(g: &Game, p: PlayerId, m: PermId) -> Option<f64> {
    reenter_bonus(g, p, m, g.active == Some(p) && g.step == Step::End)
}

/// the Oracle line: p's own main phase, Thassa's Oracle in hand and castable now, the `n` draws no larger than the
/// library (a draw from an empty library loses at the next state check, before any Oracle), and the library within the
/// Oracle's reach after them (`combos::oracle_prio`: devotion plus the Oracle's own two)
fn oracle_covers(g: &Game, p: PlayerId, n: usize, library: usize) -> bool {
    if g.active != Some(p) || !matches!(g.step, Step::Main1 | Step::Main2) || n > library {
        return false;
    }
    let Some(o) = g.db.id("Thassa's Oracle").filter(|c| g.player(p).hand.contains(c)) else { return false };
    let d = g.db.get(o);
    crate::engine::cast::castable(g, p, o, "hand")
        && crate::engine::mana::can_pay_spell(g, p, o, d.generic, &d.pips, false)
        && library - n <= crate::impls::combos::oracle_devotion(g, p) + 2
}

/// engine steps the forecast of his enter may take (the line planner's budget for a play)
const FORECAST_WORK: u64 = 4_000;

/// What Karn entering under p's control would do to p's library: (cards drawn, whether a draw came from an empty library).
/// Played on a copy of the game, so the trigger count is the real dispatch's (Panharmonicon-likes by what he is, an opposing
/// Elesh Norn or Hushbringer, a source extra such as Roaming Throne) and nothing real is changed. The copy is unopposed (as
/// the line planner's copy: `plan_for`, no look-ahead, its own budget of steps), so no answer from the table thins the draw
/// out of the forecast. The opponents' hands are not read (they hold Islands in the copy). None if the copy could not be
/// played, out of steps included.
fn forecast_entry(g: &Game, p: PlayerId, karn: CardId) -> Option<(usize, bool)> {
    let mut g2 = g.clone(); // (a copy never has people in it: `control::Humans`)
    g2.log = None;
    g2.audit = None;
    g2.in_search = true;
    g2.plan_for = Some(p);
    g2.work_cap = g2.work + FORECAST_WORK;
    let island = g2.db.id("Island")?;
    for q in g2.opps(p).collect::<Vec<_>>() {
        let n = g2.player(q).hand.len();
        g2.player_mut(q).hand = vec![island; n];
    }
    let before = g2.player(p).library.len();
    let enter = crate::engine::zones::Enter { sick: false, was_cast: true, ..Default::default() };
    crate::engine::zones::enter(&mut g2, p, karn, enter).ok()?;
    let pl = g2.player(p);
    let won = g2.over && g2.winner == Some(p);
    Some((before.saturating_sub(pl.library.len()), !won && (pl.decked || !pl.alive)))
}

/// The most cards his enter draw can take now, read from the board: a card for each colour among his other artifacts (at most
/// five), once for the trigger and each additional time the event copiers give it (`enters_trigger_times`, which counts them
/// for an artifact token) and the source extras that could apply to him (`stack::source_extra_ceiling`).
fn draw_bound(g: &Game, p: PlayerId, colours: usize) -> usize {
    colours * instances(g, p)
}

/// how many times a trigger of his entering can happen at most, by the board (see `draw_bound`)
fn instances(g: &Game, p: PlayerId) -> usize {
    crate::engine::hooks::enters_trigger_times(g, p, None, None) as usize
        + crate::engine::stack::source_extra_ceiling(g, p)
}

/// p's other live permanents that can act when a creature enters under p's control: a card with an enters hook (Guardian
/// Project draws a card for a creature with a new name) or a compiled triggered ability. Their draws are not Karn's own, so
/// `draw_bound` does not cover them.
fn entry_listeners(g: &Game, p: PlayerId) -> usize {
    use crate::dsl::model::Ability;
    g.player(p)
        .perms
        .iter()
        .filter(|&&m| {
            let x = g.perm(m);
            x.on_bf
                && !x.phased
                && !x.neutered
                && x.ability_cd().is_some_and(|c| {
                    g.registry.get(c).is_some_and(|i| i.handles(crate::hooks::Event::Etb))
                        || g.db.get(c).abilities.iter().any(|a| matches!(a, Ability::Triggered { .. }))
                })
        })
        .count()
}

/// how many cards at most each such listener is allowed to take, per instance, in the bound of the forecast: as many as a
/// trigger of his own (a card for each of five colours). The listeners' real draws are not bounded by anything the board
/// shows; the forecast measures them whenever the library is within this allowance, which is a board-derived guess, not a proof.
const LISTENER_DRAWS: usize = 5;

/// the AI's cast priority (see the module doc): 0 when his own enter draw (and what the player's other entry listeners draw
/// as he enters) would leave no card in the library (a loss at the next draw, or at once), unless an outlet is on the
/// battlefield or the Oracle line covers it. The forecast runs only when the library is no larger than the most the board lets
/// his trigger and the listeners draw; a forecast that cannot be played then counts as a draw that decks him (the guard fails
/// closed)
fn karn_prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    let colours = colour_set(g, p, None).count() as i32;
    let library = g.player(p).library.len();
    let bound = draw_bound(g, p, colours as usize) + entry_listeners(g, p) * LISTENER_DRAWS * instances(g, p);
    if bound > 0 && library <= bound && !crate::engine::repl::labman(g, p) {
        match forecast_entry(g, p, c) {
            Some((n, overdrew)) if overdrew || (n > 0 && library <= n && !oracle_covers(g, p, n, library)) => return 0,
            Some(_) => {}
            None => return 0,
        }
    }
    PRIO_BASE + PRIO_STEP * colours
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, KARN_GILDED)?;
    c.etb = Some(karn_etb);
    c.prio = Some(karn_prio);
    Ok(())
}
