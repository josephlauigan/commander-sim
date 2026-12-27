//! Mycosynth Golem: its own affinity and an independent affinity instance granted by each copy.
use crate::cards::{CardDb, Types};
use crate::engine::values::is_artifact_perm;
use crate::hooks::{Registry, Src};
use crate::ids::{CardId, PlayerId};
use crate::state::Game;

/// The artifacts p controls, the one count of them: the permanents (cards, artifact tokens, what was marked one) and
/// artifact lands, each once, none phased out, and the Treasure, Food, Clue and Blood tokens kept as counters.
/// Lattice's unmodelled artifact layer is deliberately not inferred here; Karn's upkeep count stays unchanged.
pub fn artifacts(g: &Game, p: PlayerId) -> i32 {
    let pl = g.player(p);
    let live = |m| g.perm(m).on_bf && !g.perm(m).phased && is_artifact_perm(g, m);
    let n = pl.perms.iter().filter(|&&m| live(m)).count() as u64
        + pl.lands.iter().filter(|&&m| !pl.perms.contains(&m) && live(m)).count() as u64
        + pl.tokens_there().treasures as u64
        + pl.tokens_there().foods as u64
        + pl.tokens_there().clues as u64
        + pl.tokens_there().bloods as u64;
    n.min(i32::MAX as u64) as i32
}
fn affinity(g: &Game, p: PlayerId, _: CardId) -> i32 {
    -artifacts(g, p)
}
fn grant(g: &Game, src: Src, p: PlayerId, c: CardId) -> i32 {
    let d = g.db.get(c);
    if p == g.perm(src).owner && d.creature && d.types.has(Types::ARTIFACT) { -artifacts(g, p) } else { 0 }
}
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, "Mycosynth Golem")?;
    c.self_cost = Some(affinity);
    c.cost = Some(grant);
    Ok(())
}
