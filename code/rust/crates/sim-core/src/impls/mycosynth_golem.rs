//! Mycosynth Golem: its own affinity and an independent affinity instance granted by each copy.
use crate::cards::{CardDb, Types};
use crate::engine::values::artifact_count;
use crate::hooks::{Registry, Src};
use crate::ids::{CardId, PlayerId};
use crate::state::Game;

/// the artifacts p controls (`values::artifact_count`)
pub fn artifacts(g: &Game, p: PlayerId) -> i32 {
    artifact_count(g, p) as i32
}
fn affinity(g: &Game, p: PlayerId, _: CardId) -> i32 {
    -(artifact_count(g, p) as i32)
}
fn grant(g: &Game, src: Src, p: PlayerId, c: CardId) -> i32 {
    let d = g.db.get(c);
    if p == g.perm(src).owner && d.creature && d.types.has(Types::ARTIFACT) {
        -(artifact_count(g, p) as i32)
    } else {
        0
    }
}
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, "Mycosynth Golem")?;
    c.self_cost = Some(affinity);
    c.cost = Some(grant);
    Ok(())
}
