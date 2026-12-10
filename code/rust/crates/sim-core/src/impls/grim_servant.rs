//! Grim Servant ({3}{B} Creature - Zombie Warlock 3/2, menace). Oracle text (data/scryfall_cache.json): "When this
//! creature enters, search your library for a card with mana value less than or equal to your devotion to black, reveal
//! it, put it into your hand, then shuffle. You lose 3 life."
//!
//! Menace is compiled from the card data. The enter trigger is card code, because the ability language has no search
//! limit that is read as the trigger resolves (the compiled version searched for any card). It is:
//!
//! - **A triggered ability that uses the stack** (an `etb` hook not marked at once): the table may respond, an
//!   opponent's Elesh Norn, Mother of Machines and Hushbringer blank it, and your own Elesh Norn, Panharmonicon and the
//!   like run it once more per extra instance (each instance counts devotion, searches, shuffles and loses 3 as it
//!   resolves). Undying, Marchesa's return, a reanimation spell, a blink or a copy token entering each trigger it again.
//! - **Devotion is counted as the trigger resolves** (CR 700.5, 603.4): every {B} (a hybrid or Phyrexian {B} symbol too:
//!   `CardDef::devotion_to`) in the mana costs of the permanents the controller has on the battlefield and not phased
//!   out, Grim Servant itself included while it is there (its own {B} makes the least devotion 1). A face-down permanent
//!   has no mana cost; a token has none unless it is a copy of a card. If Grim Servant has already left the
//!   battlefield, its {B} is no longer counted (nothing remembers it).
//! - **The AI** never casts it at 3 life or less (`kills_its_caster`, read by `brain::main_options`).
//! - **The search**: any card in the library with mana value at most that devotion (a land is mana value 0, so it
//!   always qualifies; {X} counts 0 in the library). It may fail to find a card: the library is shuffled and 3 life
//!   are lost anyway. The AI takes what `t1::tutor_named` takes (the plan's wish list, a tutor for a wished card, then
//!   the card it wants most that it does not hold); a person is asked. The found card is revealed (`REVEALS`, the log
//!   names it for everyone).

use crate::cards::CardDb;
use crate::engine::life::lose_life;
use crate::engine::stack::trigger_window;
use crate::flow::Res;
use crate::hooks::{Registry, Src};
use crate::ids::{PermId, PlayerId};
use crate::state::{DataKey, Game};

pub const GRIM_SERVANT: &str = "Grim Servant";

/// p's devotion to black: each {B} (hybrid and Phyrexian symbols included) in the mana costs of the permanents p
/// controls, phased-out and face-down ones not
pub fn devotion_to_black(g: &Game, p: PlayerId) -> u32 {
    let mut seen: Vec<PermId> = Vec::new();
    let mut n = 0usize;
    for &m in g.player(p).perms.iter().chain(g.player(p).lands.iter()) {
        if seen.contains(&m) {
            continue; // an animated land can sit in both lists
        }
        seen.push(m);
        let x = g.perm(m);
        if !x.on_bf || x.phased || x.data.truthy(DataKey::Facedown) {
            continue;
        }
        if let Some(c) = x.cd {
            n += g.db.get(c).devotion_to("B");
        }
    }
    n as u32
}

/// the AI never casts Grim Servant at 3 life or less: its enter trigger's "You lose 3 life" would kill it
pub fn kills_its_caster(g: &Game, p: PlayerId, c: crate::ids::CardId) -> bool {
    &*g.db.get(c).name == GRIM_SERVANT && g.player(p).life <= 3
}

/// "When this creature enters, search your library for a card with mana value less than or equal to your devotion to
/// black, reveal it, put it into your hand, then shuffle. You lose 3 life."
fn grim_servant_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = crate::engine::hooks::trigger_controller(g, src);
    if !trigger_window(g, o, Some(src), "search for a card, lose 3 life", Some(5.0))? {
        return Ok(()); // countered
    }
    let dev = devotion_to_black(g, o);
    crate::glog!(g, "  Grim Servant: devotion to black {dev}");
    super::t1::tutor_named(g, o, &|g, c| g.db.get(c).cmc <= dev, 1, "hand", GRIM_SERVANT)?; // shuffles, found or not
    lose_life(g, o, 3, Some(o), "drain", None)
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, GRIM_SERVANT)?.etb = Some(grim_servant_etb);
    Ok(())
}
