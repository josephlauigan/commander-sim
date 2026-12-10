//! Thraximundar ({4}{U}{B}{R} Legendary Creature - Zombie Assassin 6/6, haste). Oracle text (data/scryfall_cache.json):
//! "Haste. Whenever Thraximundar attacks, defending player sacrifices a creature of their choice. Whenever a player
//! sacrifices a creature, you may put a +1/+1 counter on Thraximundar."
//!
//! Haste, the 6/6 body and the cost come from the card data (tags in data/card_overrides.toml; `dsl = []` because the
//! compiled version has no "defending player sacrifices" or "a player sacrifices" form). Both triggers are card code:
//!
//! - **The attack trigger** (`Event::Attack`, on the stack): when Thraximundar is among the attackers and the attacking
//!   player is his controller, the player he is attacking sacrifices a creature of their choice (`zones::edict`: the AI
//!   gives up the creature it values least, a person is asked). The engine announces an attack once, naming the main
//!   defender, so the hook reads Thraximundar's own target from `g.atk_targets` (a split attack can send him at another
//!   player). The trigger does not depend on Thraximundar still being on the battlefield or on who controls him now: a
//!   queued trigger resolves after he leaves or changes control, for the player who attacked with him.
//! - **The counter trigger** (`Event::Sacrifice`, on the stack): every creature any player sacrifices (an outlet, an
//!   edict, a cost, their own or an opponent's; a token creature too) is its own trigger, so one edict that takes
//!   three creatures gives three. A Food, Treasure, Clue or Blood token, a land that is not a creature and a
//!   noncreature permanent give none, and nothing is a sacrifice when it is destroyed (Tombstone Stairwell's tokens),
//!   exiled or returned.
//!   It is a "may": a person is asked; the AI takes the counter except while its own Mikaeus, the Unhallowed is on the
//!   battlefield and Thraximundar has no +1/+1 counter yet (a counter turns his undying off, `zones::die_rest`).

use crate::cards::CardDb;
use crate::engine::repl;
use crate::engine::stack::{may_window_ask, trigger_window};
use crate::engine::values::has;
use crate::engine::zones::edict;
use crate::flow::Res;
use crate::hooks::{Registry, Sacrificed, Src};
use crate::ids::{PermId, PlayerId};
use crate::state::Game;
use crate::tag::Tag;

pub const THRAXIMUNDAR: &str = "Thraximundar";

/// "Whenever Thraximundar attacks, defending player sacrifices a creature of their choice."
fn thrax_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], d: PlayerId) -> Res<Vec<PermId>> {
    // `atk` holds only the attacking player's (`p`) creatures; no check of the source's zone or current controller, as
    // a queued trigger is independent of its source (CR 113.7a)
    if !atk.contains(&src) {
        return Ok(vec![]);
    }
    let d = g.atk_targets.iter().find(|x| x.0 == src).map_or(d, |x| x.1); // the player Thraximundar itself attacks
    if trigger_window(g, p, Some(src), "defending player sacrifices a creature", Some(4.0))? && g.player(d).alive {
        edict(g, d, false)?;
    }
    Ok(vec![])
}

/// Does the AI turn the counter down? Only for Mikaeus's undying: while its own Mikaeus is out, a Thraximundar with no
/// +1/+1 counter can come back from a death (Mikaeus gives it undying), and any counter would stop that.
fn declines_counter(g: &Game, src: Src) -> bool {
    let o = g.perm(src).owner;
    !crate::human::is_human(g, o) && g.perm(src).plus <= 0 && has(g, o, Tag::Mikaeus)
}

/// on the battlefield and not phased out (a phased-out permanent is treated as though it doesn't exist, CR 702.26b)
fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

/// "Whenever a player sacrifices a creature, you may put a +1/+1 counter on Thraximundar."
fn thrax_sacrifice(g: &mut Game, src: Src, _p: PlayerId, what: Sacrificed) -> Res {
    // only a creature permanent counts (a Food / Treasure / Clue / Blood token is `Sacrificed::Token`, a land card is
    // `Sacrificed::Card`); a creature that left reads as it last was
    let Sacrificed::Perm(m) = what else { return Ok(()) };
    if m == src || !live(g, src) || !g.is_creature(m) || declines_counter(g, src) {
        return Ok(());
    }
    let o = g.perm(src).owner;
    if may_window_ask(
        g,
        o,
        Some(src),
        "a +1/+1 counter on Thraximundar",
        Some(1.0),
        "Thraximundar: put a +1/+1 counter on it?",
    )? && live(g, src)
    {
        repl::put_plus(g, src, 1);
        crate::glog!(g, "    Thraximundar gets a +1/+1 counter ({} sacrificed)", g.perm(m).name);
    }
    Ok(())
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, THRAXIMUNDAR)?;
    c.attack = Some(thrax_attack);
    c.sacrifice = Some(thrax_sacrifice);
    Ok(())
}
