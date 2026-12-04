//! Fblthp, Impossibly Lost and Doctor Doom, Unrivaled as library-out outlets (`tymna_thrasios`): the scaffold (unit U0).
//! Every function here is a stub that answers "no" or leaves its argument unchanged, so no game changes until the unit is
//! built. The design: documents of the Tymna novel-wins work (engine design, units U0 and U1).

use crate::cards::CardDb;
use crate::flow::Res;
use crate::hooks::{Opt, Registry};
use crate::ids::{PermId, PlayerId};
use crate::state::Game;

/// the library-out outlet is live: Laboratory Maniac, a pending Fblthp trigger, or a Doctor Doom that can tap now
pub fn outlet_live(_g: &Game, _p: PlayerId) -> bool {
    false
}

/// Doctor Doom, Unrivaled that can tap now for its ability
pub fn doom_ready(_g: &Game, _p: PlayerId) -> Option<PermId> {
    None
}

/// (Doctor Doom, Lightning Greaves) when moving the Greaves onto the summoning-sick Doom would make it ready
pub fn doom_greavable(_g: &Game, _p: PlayerId) -> Option<(PermId, PermId)> {
    None
}

/// tap Doctor Doom for its ability and resolve it; true if it was activated
pub fn doom_activate(_g: &mut Game, _p: PlayerId) -> Res<bool> {
    Ok(false)
}

/// the Fblthp line could be armed this turn
pub fn fblthp_armable(_g: &Game, _p: PlayerId, _emptier_needed: bool) -> bool {
    false
}

/// cast Fblthp if it is in hand and record `fblthp_armed`; true if the line was armed
pub fn arm_fblthp(_g: &mut Game, _p: PlayerId) -> Res<bool> {
    Ok(false)
}

/// the reservation filter: keep only the options after which the emptier's cost can still be paid
pub fn keep_payable(_g: &mut Game, _p: PlayerId, _cost: (u32, String), opts: Vec<Opt>) -> Vec<Opt> {
    opts
}

/// the options filter of the menu (`ai::rules::filter_options`, through `tymna_lines::filter_opts`)
pub fn filter_opts(_g: &mut Game, _p: PlayerId, _opts: &mut Vec<Opt>) -> Res {
    Ok(())
}

pub fn register(_r: &mut Registry, _db: &CardDb) -> Result<(), String> {
    Ok(())
}
