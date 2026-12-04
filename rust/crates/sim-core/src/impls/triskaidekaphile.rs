//! Triskaidekaphile (`tymna_thrasios`): the scaffold (unit U0). Every function here is a stub that answers "no" or leaves
//! its argument unchanged, so no game changes until the unit is built. The design: engine design, units U0 and U3.

use crate::cards::CardDb;
use crate::flow::Res;
use crate::hooks::{Opt, Registry};
use crate::ids::{PermId, PlayerId};
use crate::state::Game;

/// p's Triskaidekaphile, on the battlefield and live
pub fn trisk_live(_g: &Game, _p: PlayerId) -> Option<PermId> {
    None
}

/// the options filter of the menu (the hold at exactly thirteen cards)
pub fn filter_opts(_g: &mut Game, _p: PlayerId, _opts: &mut Vec<Opt>) -> Res {
    Ok(())
}

pub fn register(_r: &mut Registry, _db: &CardDb) -> Result<(), String> {
    Ok(())
}
