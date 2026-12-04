//! Near-Death Experience and Necropotence paid on the stack (`tymna_thrasios`): the scaffold (unit U0). Every function
//! here is a stub that answers "no" or leaves its argument unchanged, so no game changes until the unit is built.
//! The design: engine design, units U0 and U2.

use crate::cards::CardDb;
use crate::flow::Res;
use crate::hooks::{Opt, Registry};
use crate::ids::{PermId, PlayerId};
use crate::state::{Game, StackItem};

/// p's Necropotence, on the battlefield, not phased, its ability not locked
pub fn necro_usable(_g: &Game, _p: PlayerId) -> Option<PermId> {
    None
}

/// activate Necropotence for `n` life (one run per point when `each`); true if it was paid
pub fn necro_activate(_g: &mut Game, _p: PlayerId, _n: i32, _each: bool) -> Res<bool> {
    Ok(false)
}

/// the Near-Death Experience line (pay down to 1 life with Teferi's Protection on the stack) is possible
pub fn nde_line_possible(_g: &Game, _p: PlayerId, _tp_arriving: bool) -> bool {
    false
}

/// the options filter of the menu (the reservation of Teferi's Protection's mana)
pub fn filter_opts(_g: &mut Game, _p: PlayerId, _opts: &mut Vec<Opt>) -> Res {
    Ok(())
}

/// a person gets priority on their own spell on the stack (their Teferi's Protection, with Necropotence to pay)
pub fn person_spell_window(_g: &Game, _q: PlayerId, _top: &StackItem) -> bool {
    false
}

/// a person gets priority in the end step of their own turn
pub fn person_end_stop(_g: &Game, _q: PlayerId) -> bool {
    false
}

pub fn register(_r: &mut Registry, _db: &CardDb) -> Result<(), String> {
    Ok(())
}
