//! Triskaidekaphile (`tymna_thrasios`, {1}{U} 1/3): "You have no maximum hand size. At the beginning of your upkeep, if you
//! have exactly thirteen cards in your hand, you win the game. {3}{U}: Draw a card." The design: engine design, units U0
//! and U3.
//!
//! - **No maximum hand size**: the `nomax` tag on the card (`turn::no_max_hand`); `values::has` skips a permanent that is
//!   phased out or has lost its abilities, so a Triskaidekaphile that Teferi's Protection phased out gives no exemption.
//! - **The upkeep win** (`trisk_upkeep`): exactly thirteen cards in `values::hand_proper` (the cards held from exile, impulse
//!   or Prosper, and Necropotence's waiting cards are not in the hand), read as the trigger goes on the stack and again as
//!   it resolves (CR 603.4). Marked `first` for the upkeep: it resolves before its controller's other upkeep triggers.
//! - **{3}{U}: draw a card** (`trisk_draw`, an `options` hook: a person's always when payable).
//!
//! **The AI** (every number and rule here is PROVISIONAL, untuned):
//! - At its own end step Necropotence pays to exactly thirteen (`necro_target`, read by `ai::decks::necro_pay`): `13 - H`
//!   cards, no more than the life above the floor allows and always leaving one card in the library; the hand size of 8 is
//!   replaced by 13 (the cleanup does not discard).
//! - In the window before its own turn (`end_of_turn_window`, `post` None, p the next player): under thirteen cards it
//!   draws with the {3}{U} ability (utility 10; Thrasios's {4} only while under thirteen, and never at a library of
//!   under three); over thirteen it casts what leaves the hand smaller by one, the cheapest first: Dark Ritual, an instant
//!   tutor that puts the card on top, a removal instant with a target; at exactly thirteen `filter_opts` drops every
//!   option whose action changes the number of cards in the real hand (tried on a copy of the game).
//! - It never draws its last card: no {3}{U} draw and no Thrasios with under two cards in the library.
//! - In its second main phase with Necropotence out and nine or more cards in hand it moves Lightning Greaves onto
//!   Triskaidekaphile (shroud for the turn cycle), unless Greaves is on a summoning-sick Doctor Doom that needs it.

use crate::ai::act;
use crate::cardcode::ability_locked;
use crate::cards::CardDb;
use crate::engine::cast::castable;
use crate::engine::mana::{can_pay, can_pay_spell, cost_of, pay};
use crate::engine::stack::{ability_run, ability_run_w, trigger_window};
use crate::engine::values::hand_proper;
use crate::engine::zones::draw;
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt, Registry, Src};
use crate::ids::{PermId, PlayerId};
use crate::state::Game;
use crate::tag::Tag;

pub const TRISK: &str = "Triskaidekaphile";
const GREAVES: &str = "Lightning Greaves";
const DOOM: &str = "Doctor Doom, Unrivaled";
const DARK_RITUAL: &str = "Dark Ritual";
/// the number of cards that wins
const THIRTEEN: usize = 13;
/// PROVISIONAL: the importance of the win trigger, as the table's answers read it
const WIN_IMP: f64 = 9.0;
/// PROVISIONAL: the utility of tuning the hand to thirteen in the window before its own turn
const TUNE_UTILITY: f64 = 10.0;
/// PROVISIONAL: the utility of moving Lightning Greaves onto Triskaidekaphile in the second main phase
const GREAVES_UTILITY: f64 = 1.0;

/// p's Triskaidekaphile, on the battlefield and live (not phased out, abilities not lost)
pub fn trisk_live(g: &Game, p: PlayerId) -> Option<PermId> {
    if !g.player(p).novel_outlets {
        return None;
    }
    g.player(p).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        x.on_bf && !x.phased && !x.neutered && &*x.name == TRISK
    })
}

/// the cards in p's real hand
fn held(g: &Game, p: PlayerId) -> usize {
    hand_proper(g, p).len()
}

/// the player whose turn follows `a`'s
fn next_after(g: &Game, a: PlayerId) -> Option<PlayerId> {
    g.after(a).find(|&q| g.player(q).alive)
}

/// is this the window before p's own turn (`brain::end_of_turn_window`, `post` None): another player's turn, p the next
fn before_own_turn(g: &Game, p: PlayerId) -> bool {
    g.active.is_some_and(|a| a != p && next_after(g, a) == Some(p))
}

/// the cards Necropotence buys at p's end step with Triskaidekaphile out (read by `ai::decks::necro_pay`, which has
/// delivered Necropotence's waiting cards already): exactly enough to reach thirteen, no more than the life above `floor`
/// allows, and always leaving one card in the library. None without Triskaidekaphile (the usual rule applies).
pub fn necro_target(g: &Game, p: PlayerId, floor: i32) -> Option<i32> {
    trisk_live(g, p)?;
    let pl = g.player(p);
    let need = THIRTEEN as i32 - held(g, p) as i32;
    Some(need.min(pl.life - floor).min(pl.library.len() as i32 - 1).max(0))
}

/// Thrasios's {4} would draw a card now (or the library is too short for it): not while Triskaidekaphile is live with thirteen
/// cards or more in the hand, nor with under two cards in the library (`tymna_cards::thrasios_options`)
pub fn thrasios_barred(g: &Game, p: PlayerId) -> bool {
    trisk_live(g, p).is_some() && (held(g, p) >= THIRTEEN || g.player(p).library.len() < 2)
}

// ------------------------------------------------------------------ the upkeep win
/// At the beginning of your upkeep, if you have exactly thirteen cards in your hand, you win the game (the "if" is read as the
/// trigger goes on the stack and again as it resolves, CR 603.4)
fn trisk_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != g.perm(src).owner || held(g, p) != THIRTEEN {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "win the game (exactly thirteen cards in hand)", Some(WIN_IMP))?
        || held(g, p) != THIRTEEN
    {
        return Ok(());
    }
    crate::ai::win(g, p, TRISK, Some(false))
}

// ------------------------------------------------------------------ {3}{U}: draw a card
/// {3}{U}: draw a card. A person may always (when the mana is there); the AI never draws its last card
fn trisk_draw(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    let human = crate::human::is_human(g, p);
    if !g.perm(src).on_bf || g.perm(src).phased || g.perm(src).neutered || !can_pay(g, p, 3, "U", false) {
        return Ok(false);
    }
    if !human && g.player(p).library.len() < 2 {
        return Ok(false);
    }
    if !pay(g, p, 3, "U", false)? {
        return Ok(false);
    }
    crate::glog!(g, "  {} draws with Triskaidekaphile ({{3}}{{U}})", g.player(p).name);
    ability_run(
        g,
        p,
        Some(src),
        None,
        "draw a card",
        None,
        None,
        |g| if g.over { Ok(()) } else { draw(g, p, 1, false) },
    )?;
    Ok(true)
}

/// Lightning Greaves (p's, live, its ability not locked) when it is worth moving onto Triskaidekaphile now
fn greaves_move(g: &Game, p: PlayerId, trisk: PermId) -> Option<PermId> {
    let gv = g.player(p).perms.iter().copied().find(|&m| {
        let x = g.perm(m);
        x.on_bf && !x.phased && !x.neutered && &*x.name == GREAVES && !ability_locked(g, m, p)
    })?;
    let on = g.perm(gv).attached;
    if on == Some(trisk) {
        return None;
    }
    // Greaves on a Doctor Doom that is still summoning-sick is there for its haste
    let needed =
        on.is_some_and(|d| g.perm(d).on_bf && &*g.perm(d).name == DOOM && crate::engine::combat::tap_sick(g, d));
    (!needed).then_some(gv)
}

/// move Lightning Greaves onto Triskaidekaphile (equip {0}, on the stack like any equip)
fn greaves_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let to = PermId(arg as u32);
    if !g.perm(src).on_bf || g.perm(src).owner != p || !g.perm(to).on_bf || g.perm(to).owner != p {
        return Ok(false);
    }
    crate::glog!(g, "  {} moves Lightning Greaves to {}", g.player(p).name, g.perm(to).name);
    ability_run_w(g, p, Some(src), None, "equip {0}", None, Some(to), 0.0, |g, _is_copy| {
        if g.perm(to).on_bf {
            g.perm_mut(src).attached = Some(to);
        }
        Ok(())
    })?;
    Ok(true)
}

/// the cards p could cast now to leave a hand over thirteen cards smaller by one (cost and legality checked): Dark Ritual,
/// instant tutors that put the card on top, removal instants with a target; each with its mana value, cheapest first
fn tune_down(g: &mut Game, p: PlayerId) -> Vec<Opt> {
    let mut out: Vec<(u32, Opt)> = vec![];
    for c in hand_proper(g, p) {
        let d = g.db.get(c);
        let ritual = &*d.name == DARK_RITUAL;
        let tutor = d.instant && (d.tag(Tag::Top) || d.tag(Tag::Seal)) && !d.sorcery;
        if !(ritual || tutor) {
            continue;
        }
        let (gn, pips) = cost_of(g, p, c);
        if !can_pay_spell(g, p, c, gn, &pips, false) || !castable(g, p, c, "hand") {
            continue;
        }
        let u = TUNE_UTILITY - 0.01 * d.cmc as f64;
        out.push((
            d.cmc,
            Opt {
                utility: u,
                label: format!("Triskaidekaphile: cast {} to reach thirteen cards", d.name),
                act: Some(Action::Cast { card: c, zone: None }),
            },
        ));
    }
    let s = crate::ai::brain::Situation::new(g, p);
    for o in crate::ai::brain::removal_options(g, p, &s) {
        let Some(Action::Removal { card, kick: 0, .. }) = &o.act else { continue };
        let d = g.db.get(*card);
        if !d.instant || d.sorcery || !hand_proper(g, p).contains(card) {
            continue;
        }
        out.push((
            d.cmc,
            Opt {
                utility: TUNE_UTILITY - 0.01 * d.cmc as f64,
                label: format!("Triskaidekaphile: {} to reach thirteen cards", o.label),
                act: o.act.clone(),
            },
        ));
    }
    out.sort_by_key(|x| x.0);
    out.into_iter().map(|x| x.1).collect()
}

/// Triskaidekaphile's options: its draw ability (a person's whenever the mana is there; the AI's per the rules above), the
/// cards that shrink a hand over thirteen, and Lightning Greaves in the second main phase
fn trisk_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != g.perm(src).owner || g.perm(src).phased || g.perm(src).neutered {
        return Ok(vec![]);
    }
    let draw_opt = |utility: f64| Opt {
        utility,
        label: "Triskaidekaphile: {3}{U}: draw a card".into(),
        act: Some(Action::Ability { src, f: trisk_draw, arg: 0 }),
    };
    if crate::human::is_human(g, p) {
        return Ok(if can_pay(g, p, 3, "U", false) { vec![draw_opt(1.0)] } else { vec![] });
    }
    let h = held(g, p);
    if post.is_none() && before_own_turn(g, p) {
        if h < THIRTEEN && g.player(p).library.len() >= 2 && can_pay(g, p, 3, "U", false) {
            return Ok(vec![draw_opt(TUNE_UTILITY)]);
        }
        if h > THIRTEEN {
            return Ok(tune_down(g, p));
        }
        return Ok(vec![]);
    }
    if post == Some(true)
        && g.active == Some(p)
        && h >= 9
        && super::near_death::necro_usable(g, p).is_some()
        && let Some(gv) = greaves_move(g, p, src)
    {
        return Ok(vec![Opt {
            utility: GREAVES_UTILITY,
            label: "Triskaidekaphile: move Lightning Greaves onto it".into(),
            act: Some(Action::Ability { src: gv, f: greaves_go, arg: src.0 as i64 }),
        }]);
    }
    Ok(vec![])
}

/// the menu's filter, in the window before the AI's own turn at exactly thirteen cards in hand: every option whose action would
/// change the number of cards in the real hand is dropped (each tried on a copy of the game). The hold: the upkeep wins
pub fn filter_opts(g: &mut Game, p: PlayerId, opts: &mut Vec<Opt>) -> Res {
    if crate::human::is_human(g, p) || !before_own_turn(g, p) || trisk_live(g, p).is_none() || held(g, p) != THIRTEEN {
        return Ok(());
    }
    let mut keep = Vec::with_capacity(opts.len());
    for o in std::mem::take(opts) {
        let Some(a) = &o.act else {
            keep.push(o);
            continue;
        };
        let mut g2 = super::near_death::copy_of(g);
        let same = matches!(act::perform(&mut g2, p, a), Ok(_)) && held(&g2, p) == THIRTEEN && g2.player(p).alive;
        if same {
            keep.push(o);
        } else {
            g.player_mut(p).stat("trisk_hold_dropped", 1);
        }
    }
    *opts = keep;
    Ok(())
}

// ------------------------------------------------------------------ registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, TRISK)?;
    c.upkeep = Some(trisk_upkeep);
    *c = c.first(Event::Upkeep); // before its controller's other upkeep triggers (Mana Crypt, The One Ring)
    c.options = Some(trisk_options);
    Ok(())
}
