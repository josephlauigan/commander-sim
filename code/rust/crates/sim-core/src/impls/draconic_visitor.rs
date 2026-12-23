//! Artifact-token replacement and its mandatory Ganax loop. The loop is iterative so DSL depth cannot truncate it.
use crate::cards::Colors;
use crate::engine::zones::{Tokens, make_tokens};
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;

pub const VISITOR: &str = "Draconic Visitor";
pub const GANAX: &str = "Ganax, Astral Hunter";

fn named(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).perms.iter().any(|&m| {
        let x = g.perm(m);
        x.on_bf && !x.phased && !x.neutered && x.ability_name(&g.db) == name
    })
}
pub fn active(g: &Game, p: PlayerId) -> bool {
    named(g, p, VISITOR)
}
pub fn outlet(g: &Game, p: PlayerId) -> bool {
    ["Terror of the Peaks", "Scourge of Valkas", "Dragon Tempest"].iter().any(|n| named(g, p, n))
}
pub fn piece(name: &str) -> bool {
    matches!(name, VISITOR | GANAX)
}
pub fn held(g: &Game, p: PlayerId, c: CardId) -> bool {
    piece(&g.db.get(c).name) && crate::ai::plan_data::held_back(g, p, c)
}

/// Raw token count: make_tokens applies the doublers exactly once. Multiple Visitors replace only once.
pub fn replace(g: &mut Game, p: PlayerId, n: u32) -> Res<Vec<PermId>> {
    g.player_mut(p).visitor_pending = g.player(p).visitor_pending.saturating_add(n);
    if g.player(p).visitor_busy {
        return Ok(vec![]);
    }
    g.player_mut(p).visitor_busy = true;
    let batch = crate::human::choices::batch_begin(g, p);
    let result = (|| {
        let mut out = vec![];
        while g.player(p).visitor_pending > 0 && !g.over {
            let n = std::mem::take(&mut g.player_mut(p).visitor_pending);
            let made = make_tokens(
                g,
                p,
                Tokens {
                    fly: true,
                    color: Some(Colors::from_letters("R")),
                    types: vec!["dragon"],
                    ..Tokens::new(n, 5)
                },
            )?;
            if made.is_empty() {
                break;
            } // TOKEN_CAP: no progress must end the driver.
            out.extend(made);
            if g.player(p).visitor_pending > 0 && !outlet(g, p) {
                // Named limit: the engine has no draw outcome for a mandatory loop (CR 104.4b).
                g.player_mut(p).stat("visitor_loop_no_outlet", 1);
                break;
            }
        }
        Ok(out)
    })();
    // Cancellation, trigger probes and OutOfWork unwind here too.
    g.player_mut(p).visitor_busy = false;
    g.player_mut(p).visitor_pending = 0;
    crate::human::choices::batch_end(g, batch);
    result
}
