//! Guiding Hydra ({X}{W}, 1/0 Hydra Horror; registered with the Trostani deck, 2026-11-28).
//!
//! - "This creature enters with X +1/+1 counters on it": X is the X it was cast with (`DataKey::CastX`); a copy of the permanent
//!   (a clone, a blink) or a card put onto the battlefield has X = 0 and dies; a copy of the spell keeps X and enters with X counters (CR 707.10). The counters are a placement, so Doubling Season, Branching Evolution,
//!   Conclave Mentor and the other counter effects apply (`trostani_counters::scourge_as` does the same for the Scourge).
//! - "At the beginning of combat on your turn, you may remove a +1/+1 counter from this creature. If you do, put a +1/+1
//!   counter on each other creature you control": a trigger (`each_combat`) that goes on the stack, so the table may respond;
//!   a person is asked at resolution, after the table's responses (and not at all if the Hydra is gone or no other creature is left). The creatures that get a counter are the ones on the battlefield as it resolves, and
//!   each gets its own placement through every counter effect (Wildwood Scourge grows once for each other non-Hydra creature).
//!   The AI uses it when it puts more counters on the others than it takes off the Hydra (a doubler makes one creature
//!   enough) and the Hydra stays alive (a 1/0 with one counter left is a 2/1, so it keeps at least one).

use crate::cards::CardDb;
use crate::engine::repl;
use crate::engine::stack::trigger_window;
use crate::engine::values::etgh;
use crate::flow::Res;
use crate::hooks::{Registry, Src};
use crate::ids::{PermId, PlayerId};
use crate::state::Game;

const HYDRA: &str = "Guiding Hydra";
const NAME: &str = "remove a +1/+1 counter, a +1/+1 counter on each other creature you control";

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

/// the other creatures `o` controls
fn others(g: &Game, o: PlayerId, src: PermId) -> Vec<PermId> {
    g.player(o).perms.iter().copied().filter(|&m| m != src && live(g, m) && g.is_creature(m)).collect()
}

/// would the AI use it: it keeps the Hydra alive and puts more counters on the others (every counter effect counted) than it
/// takes off the Hydra
fn worth(g: &Game, o: PlayerId, src: PermId, others: &[PermId]) -> bool {
    if etgh(g, src) <= 1 {
        return false; // the last counter would kill it (its toughness is its counters)
    }
    let put = others
        .iter()
        .map(|&m| repl::counters(g, o, repl::On::Perm(m), repl::Ctr::Plus, 1, repl::Path::ALL).max(0))
        .fold(0i32, |a, k| a.saturating_add(k));
    put >= 2
}

/// the beginning of combat on its controller's turn
fn combat(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let o = g.perm(src).owner;
    if p != o || g.active != Some(o) || !live(g, src) || g.perm(src).plus <= 0 {
        return Ok(());
    }
    let cands = others(g, o, src);
    if cands.is_empty() {
        return Ok(());
    }
    if !crate::human::is_human(g, o) && !worth(g, o, src, &cands) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), NAME, Some(4.0))? {
        return Ok(());
    }
    // as it resolves: "if you do" needs a counter to remove, and the creatures are those on the battlefield now
    if !live(g, src) || g.perm(src).plus <= 0 {
        return Ok(());
    }
    let each = others(g, o, src);
    if crate::human::is_human(g, o) {
        // a person chooses now (the question is asked only if there is still a counter to remove, and counts the creatures that
        // are still there)
        if each.is_empty() {
            return Ok(());
        }
        let prompt = format!(
            "{HYDRA}: remove a +1/+1 counter from it and put a +1/+1 counter on each of the other {} creatures you control?",
            each.len()
        );
        if !crate::human::choices::yes_no(g, o, &prompt)? {
            return Ok(());
        }
    } else if !worth(g, o, src, &each) {
        // the AI's choice is made as it resolves (the table's responses, and each copy of the trigger that resolved before this
        // one, may have changed the board): it does not take the counter that kills the Hydra, or move one for none gained
        return Ok(());
    }
    repl::resolving_with(g, |g| {
        g.perm_mut(src).plus -= 1;
        let (mut put, mut n) = (0, 0);
        for &m in &each {
            if g.perm(m).on_bf {
                put += repl::put_counters(g, o, m, 1);
                n += 1;
            }
        }
        crate::glog!(g, "    {HYDRA}: a counter off, {put} counters on {n} other creatures");
        Ok(())
    })?;
    g.bf_ver += 1;
    Ok(())
}

/// the X the AI pays: what it has to spare, at most five (the rest keeps mana for Trostani and the activations)
fn cast_x(_g: &Game, _p: PlayerId, _c: crate::ids::CardId, spare: u32) -> u32 {
    spare.min(5)
}

/// not cast for less than X = 2 (X = 1 is a 2/1 that cannot use its trigger)
fn prio(g: &Game, p: PlayerId, _c: crate::ids::CardId) -> i32 {
    if crate::engine::mana::total_mana(g, p, false) >= 3 { 30 } else { 0 }
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, HYDRA)?;
    c.as_enters = Some(super::trostani_counters::scourge_as);
    c.cast_x = Some(cast_x);
    c.prio = Some(prio);
    c.each_combat = Some(combat);
    Ok(())
}
