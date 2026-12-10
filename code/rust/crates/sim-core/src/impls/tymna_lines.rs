//! The options-filter dispatcher of the Tymna novel-wins cards (unit U0): one call site in `ai::rules::filter_options`. It
//! returns at once unless the seat's deck holds one of the four cards (`Player::novel_outlets`), so every other deck's
//! menu is untouched.

use crate::flow::Res;
use crate::hooks::Opt;
use crate::ids::PlayerId;
use crate::state::Game;

pub fn filter_opts(g: &mut Game, p: PlayerId, opts: &mut Vec<Opt>) -> Res {
    if !g.player(p).novel_outlets {
        return Ok(());
    }
    super::library_out::filter_opts(g, p, opts)?;
    super::near_death::filter_opts(g, p, opts)?;
    super::triskaidekaphile::filter_opts(g, p, opts)
}
