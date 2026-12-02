//! The Gix deck's backup cards (batch D): Doom Whisperer's AI rule and the land face of Fell the Profane // Fell Mire.
//! The other backup cards (Bitterblossom, Bitterbloom Bearer, Drana, Hero's Downfall, Ravenous Chupacabra, Sword of Light
//! and Shadow, and Fell the Profane's spell side) are compiled from their Oracle text and need no code;
//! `tests/cards_gix_backup.rs` checks each against it.
//!
//! - **Doom Whisperer** (`Pay 2 life: Surveil 2`, any time): hand-written so that the AI does not pay life the way the
//!   compiled ability did (whenever its life was over 7, up to three times a round). The AI surveils only at life 15 or
//!   more (before the payment), with at least 5 cards in its library (`WHISPERER_MIN_LIBRARY`: the surveil can bin both
//!   top cards), at most once a turn, and only in the end-of-turn window before its own turn (the options hook with
//!   `post == None`), never in a main phase: provisional AI constants, unmeasured. The rules are the compiled
//!   ability's: 2 life as the cost, then surveil 2 on the stack. A person's ability is listed in `human/gix.rs`.
//! - **Fell the Profane // Fell Mire**: the spell side is compiled (destroy target creature or planeswalker). The land
//!   face is the Witch-Blessed Meadow pattern (`yoshimaru_cards.rs`): the card data types the card as its front face, so
//!   the engine's land play never takes it; it is offered as a land through `hand_options` (the AI as for every modal
//!   land, `t6_lands::mdfc_land_opt`: only when short of lands; a person any time they could play a land), taps for {B}
//!   through `land_cols`, and its `land_etb` hook marks it `DataKey::LandFace` (a land, not an instant; no spell
//!   effects). "As this land enters, you may pay 3 life. If you don't, it enters tapped": a person is asked, the AI pays
//!   by the shared land-payment rule; with Spelunking out nothing is paid and it enters untapped, under Blood Moon it is
//!   a Mountain without the ability, so nothing is paid or asked (and it stays the land face, `moon_land_face`); under an
//!   opposing Thalia, Heretic Cathar or Archon of Emeria it enters tapped whatever is paid, so nothing is paid or asked
//!   (`turn::opp_taps_nonbasic`, shared with Witch-Blessed Meadow; Spelunking, checked first, still wins). A card
//!   Moonstone or Containment Construct exiled is held in the hand list with its play mark, so the same land play takes
//!   it and `trim_play_marks` clears the mark (L3 does not occur: `adv_fell_mire_from_moonstone_exile`). The land face is
//!   not offered from the graveyard or from exile by any other permission (the engine limit every modal land shares).

use super::t3::ability;
use crate::cards::{CardDb, Colors};
use crate::engine::life::lose_life;
use crate::engine::mana::moon_card;
use crate::engine::stack::ability_run_w;
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{DataKey, Game, Val};

pub const DOOM_WHISPERER: &str = "Doom Whisperer";
pub const FELL: &str = "Fell the Profane // Fell Mire";

/// the AI surveils with Doom Whisperer only at this life or more, before paying the 2 (provisional, unmeasured)
pub const WHISPERER_LIFE_FLOOR: i32 = 15;
/// the AI surveils with Doom Whisperer only with this many cards in its library or more: the surveil can bin both of
/// the top cards, so with a tiny library the next draw loses (provisional, unmeasured)
pub const WHISPERER_MIN_LIBRARY: usize = 5;
/// the life Doom Whisperer's ability costs
pub const WHISPERER_COST: i32 = 2;
/// Doom Whisperer's slot in `Player::act_uses` (it has no compiled abilities, so no index is taken): the turn the AI
/// last used it
const WHISPERER_SLOT: u16 = 0;

// ================================================================== Doom Whisperer
/// can p pay Doom Whisperer's 2 life and use it now: its controller's, on the battlefield with abilities, not locked,
/// and a life total that can pay
pub fn whisperer_usable(g: &Game, p: PlayerId, src: PermId) -> bool {
    let x = g.perm(src);
    let pl = g.player(p);
    x.owner == p
        && x.on_bf
        && !x.phased
        && pl.alive
        && !pl.life_locked
        && pl.life >= WHISPERER_COST
        && !crate::cardcode::ability_locked(g, src, p)
}

/// the AI's rule: life at the floor or more, a library of at least `WHISPERER_MIN_LIBRARY` cards, and not yet used this
/// turn
fn whisperer_ai_ready(g: &Game, p: PlayerId, src: PermId) -> bool {
    whisperer_usable(g, p, src)
        && g.player(p).life >= WHISPERER_LIFE_FLOOR
        && g.player(p).library.len() >= WHISPERER_MIN_LIBRARY
        && g.player(p).act_uses.get(&(src, WHISPERER_SLOT)).is_none_or(|&(st, _)| st != g.turn_stamp())
}

/// the AI's Doom Whisperer: only in the end-of-turn window before its own turn (`post == None`)
fn whisperer_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some() || !whisperer_ai_ready(g, p, src) {
        return Ok(vec![]);
    }
    Ok(vec![ability(1.0, "Doom Whisperer (pay 2 life: surveil 2)".into(), src, whisperer_go, 0)])
}

/// the AI's activation (an `Action::Ability`): refused unless its rule holds
pub fn whisperer_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !whisperer_ai_ready(g, p, src) {
        return Ok(false);
    }
    let st = g.turn_stamp();
    g.player_mut(p).act_uses.insert((src, WHISPERER_SLOT), (st, 1));
    surveil(g, src, p)
}

/// "Pay 2 life: Surveil 2": the life is the cost, the surveil goes on the stack. The caller checked `whisperer_usable`.
pub fn surveil(g: &mut Game, src: PermId, p: PlayerId) -> Res<bool> {
    lose_life(g, p, WHISPERER_COST, Some(p), "other", None)?;
    crate::glog!(g, "  {} activates Doom Whisperer: pays {} life", g.player(p).name, WHISPERER_COST);
    ability_run_w(g, p, Some(src), None, "surveil 2", None, None, 0.0, |g, _| crate::cardcode::scry(g, p, 2, true))?;
    crate::engine::life::check_state(g)?; // paying the life to 0 is lost at once
    Ok(true)
}

// ================================================================== Fell the Profane // Fell Mire
fn fell_cols(_g: &Game, _p: PlayerId, _l: PermId) -> Colors {
    Colors::from_letters("B")
}

/// as the land enters (before landfall and the land-enters event): it is the land face
fn fell_land_etb(g: &mut Game, _p: PlayerId, l: PermId) -> Res {
    g.perm_mut(l).data.set(DataKey::LandFace, Val::Bool(true));
    Ok(())
}

/// the face a modal card entered as is a characteristic, not an ability: Blood Moon makes Fell Mire a Mountain but does
/// not turn it back into an instant (`cardcode::land_etb` runs no land's enters hook under Blood Moon and calls this)
pub(crate) fn moon_land_face(g: &mut Game, l: PermId) {
    if &*g.db.get(g.perm(l).card()).name == FELL {
        g.perm_mut(l).data.set(DataKey::LandFace, Val::Bool(true));
    }
}

fn fell_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if !crate::human::is_human(g, p) {
        // the AI's rule for when to play such a card as a land, but this card's own land play (`fell_go`)
        let opt = super::t6_lands::mdfc_land_opt(g, c, p, post);
        return Ok(opt
            .map(|o| Opt { act: Some(Action::Plan { f: fell_go, arg: c.0 as i64 }), ..o })
            .into_iter()
            .collect());
    }
    let pl = g.player(p);
    let allowed = 1 + crate::cardcode::extra_lands(g, p) + pl.extra_land_now;
    if post.is_none() || g.active != Some(p) || pl.lands_played >= allowed || !pl.hand.contains(&c) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 2.5,
        label: "play Fell the Profane as a land (Fell Mire)".into(),
        act: Some(Action::Plan { f: fell_go, arg: c.0 as i64 }),
    }])
}

/// the land play of Fell Mire for the card `arg` in p's hand (an `Action::Plan`): the 3 life is asked (a person) or
/// paid (the AI) only when it can untap the land, so not with Spelunking, under Blood Moon or under an opposing Thalia or
/// Archon (`turn::opp_taps_nonbasic`)
pub fn fell_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let human = crate::human::is_human(g, p);
    let allowed = 1 + crate::cardcode::extra_lands(g, p) + g.player(p).extra_land_now;
    let Some(i) = g.player(p).hand.iter().position(|&x| x == c) else { return Ok(false) };
    if g.player(p).lands_played >= allowed || (human && crate::human::legal::sorcery_timing(g, p).is_some()) {
        return Ok(false);
    }
    g.player_mut(p).hand.remove(i);
    // "As this land enters, you may pay 3 life": only with the life to pay (not while the player's life can't change),
    // and not with Spelunking out (the land enters untapped whatever is paid) or under Blood Moon (a Mountain has no such
    // ability of its own: nothing is paid or asked); and not under an opposing Thalia, Heretic Cathar or Archon of
    // Emeria, which taps it whatever is paid (`forced`: nothing is paid or asked, and Spelunking, checked first, still wins)
    let free = super::t12_windgrace::lands_enter_untapped(g, p) || moon_card(g, c);
    let forced = !free && crate::engine::turn::opp_taps_nonbasic(g, p);
    let can_pay = !g.player(p).life_locked;
    let paid = !free
        && !forced
        && can_pay
        && if human {
            g.player(p).life >= 3
                && crate::human::choices::yes_no(g, p, "Fell Mire: pay 3 life so it enters untapped?")?
        } else {
            crate::engine::turn::pays_for_land(g, p, c, 3)
        };
    if paid {
        lose_life(g, p, 3, Some(p), "other", None)?;
    }
    crate::engine::turn::play_land_card(g, p, c, "plays")?;
    if let Some(&l) = g.player(p).lands.last().filter(|&&l| g.perm(l).card() == c) {
        if !paid && !free {
            g.perm_mut(l).tapped = true;
        }
        super::t6_lands::traitors_check(g, p, l)?;
    }
    crate::engine::life::check_state(g)?; // paying the life to 0 is lost at once
    Ok(true)
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, DOOM_WHISPERER)?.options = Some(whisperer_options);
    let c = r.card(db, FELL)?;
    c.land_cols = Some(fell_cols);
    c.land_etb = Some(fell_land_etb);
    c.hand_options = Some(fell_options);
    Ok(())
}
