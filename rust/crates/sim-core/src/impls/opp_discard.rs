//! The Gix deck's cards that make opponents discard: Hypnotic Specter and Aclazotz, Deepest Betrayal // Temple of the
//! Dead.
//!
//! **Hypnotic Specter**: whenever it deals damage to an opponent, that player discards a card at random
//! (`zones::discard_random`: one discard event). Only combat damage to a player fires `Event::CombatDamage`, which is
//! the only damage this deck's Specter deals; a double striker's second hit triggers again.
//!
//! **Aclazotz** (4/4 flying, lifelink):
//! - Attacks: each opponent discards a card of its choice (`cast::discard_worst`: the AI's choice, a person picks), and
//!   you draw a card for each opponent who can't (an empty hand: `values::hand_count`, the cards really in the hand).
//!   The players with a card discard one event each, in turn order, then the draws.
//! - Whenever an opponent discards a land card (any source, any number of cards: one trigger each), a 1/1 black Bat
//!   with flying. The land face (below) is not a creature and hears nothing.
//! - Dies: it returns to the battlefield tapped and transformed under its owner's control: the **Temple of the Dead**, a
//!   land that taps for {B} (`DataKey::LandFace`, as Witch-Blessed Meadow is). It enters as a land (landfall, the
//!   land-enters event).
//! - The Temple, `{2}{B}, {T}`: transform it. Only if a player has one or fewer cards in hand, and only as a sorcery.
//!   It is the same permanent, not a new one that enters: it moves from the lands to the permanents, with no enters
//!   triggers; it is summoning sick if it came under its owner's control this turn (`Game::entered`), and it is tapped
//!   (the cost). The AI does it in its first main phase whenever it can pay; a person gets it with the land's other
//!   abilities (`human::alt::land_alts`), with the reason it cannot when it cannot.

use super::partials::remove_card;
use crate::cards::{CardDb, Colors};
use crate::engine::cast::discard_worst;
use crate::engine::mana::{can_pay, pay};
use crate::engine::stack::{ability_run_w, trigger_window};
use crate::engine::values::hand_count;
use crate::engine::zones::{Tokens, discard_random, draw, make_tokens};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{PermId, PlayerId};
use crate::state::{DataKey, Game, Val};
use crate::sym::Sym;

pub const SPECTER: &str = "Hypnotic Specter";
pub const ACLAZOTZ: &str = "Aclazotz, Deepest Betrayal // Temple of the Dead";

fn land_face(g: &Game, m: PermId) -> bool {
    g.perm(m).data.truthy(DataKey::LandFace)
}

// ------------------------------------------------------------------ Hypnotic Specter
/// whenever Specter deals damage to an opponent, that player discards a card at random
fn specter_hit(g: &mut Game, src: Src, _p: PlayerId, a: PermId, d: PlayerId, _dmg: i32) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    if a != src || d == o || !g.player(d).alive || !g.perm(src).on_bf {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "that player discards a card at random", None)? {
        return Ok(());
    }
    if g.player(d).alive {
        discard_random(g, d, 1)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ Aclazotz
/// whenever Aclazotz attacks, each opponent discards a card; for each opponent who can't, you draw a card
fn aclazotz_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if p != crate::engine::hooks::trigger_controller(g, src) || !atk.contains(&src) || land_face(g, src) {
        return Ok(vec![]);
    }
    if !trigger_window(g, p, Some(src), "each opponent discards a card; you draw for each who can't", None)? {
        return Ok(vec![]);
    }
    let opps: Vec<PlayerId> = g.opps(p).collect();
    let cant = opps.iter().filter(|&&q| hand_count(g, q) == 0).count() as u32;
    for q in opps {
        if g.over {
            break;
        }
        if hand_count(g, q) > 0 {
            discard_worst(g, q, 1)?; // the opponent chooses: a person is asked
        }
    }
    if cant > 0 && g.player(p).alive {
        draw(g, p, cant, false)?;
    }
    Ok(vec![])
}

/// whenever an opponent discards a land card, a 1/1 black Bat creature token with flying
fn aclazotz_bat(g: &mut Game, src: Src, q: PlayerId, c: crate::ids::CardId) -> Res {
    let o = crate::engine::hooks::trigger_controller(g, src);
    if q == o || !g.player(q).alive || !g.db.get(c).land || land_face(g, src) || !g.perm(src).on_bf {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "create a 1/1 black Bat creature token with flying", None)? {
        return Ok(());
    }
    let bat = Tokens {
        fly: true,
        tgh: Some(1),
        color: Some(Colors::from_letters("B")),
        types: vec!["bat"],
        ..Tokens::new(1, 1)
    };
    make_tokens(g, o, bat)?;
    Ok(())
}

/// when Aclazotz dies, it returns to the battlefield tapped and transformed under its owner's control: the Temple of
/// the Dead, a land
fn aclazotz_dies(g: &mut Game, src: Src, m: PermId, _cause: Sym) -> Res {
    if m != src || land_face(g, m) || g.perm(m).token {
        return Ok(());
    }
    let (Some(cd), o) = (g.perm(m).cd, g.perm(m).orig) else { return Ok(()) };
    if !g.player(o).gy.contains(&cd)
        || !trigger_window(g, o, Some(m), "Aclazotz returns tapped and transformed", Some(3.0))?
    {
        return Ok(());
    }
    if !remove_card(&mut g.player_mut(o).gy, cd) {
        return Ok(()); // exiled or otherwise gone
    }
    let l = g.add_land_entering(o, cd, true);
    crate::cardcode::land_etb(g, o, l)?; // the land face (`temple_land_etb`)
    let st = g.turn_stamp();
    g.entered.retain(|e| e.0 == st);
    g.entered.push((st, l)); // under its owner's control since now: summoning sick if it transforms this turn
    crate::glog!(g, "    {} returns transformed: Temple of the Dead", g.db.get(cd).name);
    crate::engine::turn::land_arrives(g, o, l, cd)
}

// ------------------------------------------------------------------ the Temple of the Dead
fn temple_cols(_g: &Game, _p: PlayerId, _l: PermId) -> Colors {
    Colors::from_letters("B")
}

/// as the land enters: it is the land face (a land, not the creature)
fn temple_land_etb(g: &mut Game, _p: PlayerId, l: PermId) -> Res {
    g.perm_mut(l).data.set(DataKey::LandFace, Val::Bool(true));
    Ok(())
}

/// the face a modal card entered as is a characteristic, not an ability: Blood Moon makes the Temple a Mountain but does
/// not turn it back into the creature (`cardcode::land_etb` runs no land's enters hook under Blood Moon and calls this)
pub(crate) fn moon_land_face(g: &mut Game, l: PermId) {
    if &*g.db.get(g.perm(l).card()).name == ACLAZOTZ {
        g.perm_mut(l).data.set(DataKey::LandFace, Val::Bool(true));
    }
}

/// why the Temple l of p's cannot transform now (the activation rules; the cost is `temple_cost_problem`)
fn temple_problem(g: &Game, p: PlayerId, l: PermId) -> Option<String> {
    let x = g.perm(l);
    if !x.on_bf || x.owner != p || !land_face(g, l) {
        return Some("It is not the Temple of the Dead.".into());
    }
    if let Some(why) = crate::human::legal::sorcery_timing(g, p) {
        return Some(why);
    }
    if !g.players.iter().any(|q| q.alive && hand_count(g, q.id) <= 1) {
        return Some("Activate only if a player has one or fewer cards in hand.".into());
    }
    if x.tapped {
        return Some("The Temple of the Dead is tapped.".into());
    }
    None
}

/// can {2}{B} be paid with the Temple itself tapped as the cost (it cannot pay for itself)
fn temple_payable(g: &mut Game, p: PlayerId, l: PermId) -> bool {
    g.perm_mut(l).tapped = true;
    let ok = can_pay(g, p, 2, "B", false);
    g.perm_mut(l).tapped = false;
    ok
}

/// the Temple's transform ability, as a land option: the AI offers it in its first main phase when it can pay; a
/// person is offered it whenever the rules allow it
fn temple_options(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || temple_problem(g, p, l).is_some() {
        return Ok(vec![]);
    }
    let human = crate::human::is_human(g, p);
    if !human && (post != Some(false) || !temple_payable(g, p, l)) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 2.0,
        label: "Temple of the Dead ({2}{B}, {T}): transform it into Aclazotz".into(),
        act: Some(Action::Plan { f: temple_transform, arg: l.0 as i64 }),
    }])
}

/// `{2}{B}, {T}: Transform this land`: tap it, pay, and it becomes Aclazotz again (the same permanent)
fn temple_transform(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    if temple_problem(g, p, l).is_some() || crate::cardcode::ability_locked(g, l, p) {
        return Ok(false);
    }
    if !crate::human::is_human(g, p) && !temple_payable(g, p, l) {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true; // {T}: the cost, before the mana is paid (it cannot pay for itself)
    if !pay(g, p, 2, "B", false)? {
        g.perm_mut(l).tapped = false;
        return Ok(false);
    }
    crate::impls::t0_captain::became_tapped(g, l);
    crate::glog!(g, "  {} activates the Temple of the Dead: transform", g.player(p).name);
    ability_run_w(g, p, Some(l), None, "transform Temple of the Dead", None, None, 0.0, |g, _| {
        if g.perm(l).on_bf && land_face(g, l) {
            transform_back(g, l);
        }
        Ok(())
    })?;
    Ok(true)
}

/// the Temple l becomes Aclazotz: the same permanent, now a creature (not a land), summoning sick if it came under its
/// owner's control this turn
fn transform_back(g: &mut Game, l: PermId) {
    let o = g.perm(l).owner;
    let st = g.turn_stamp();
    let new = g.entered.iter().any(|e| e.0 == st && e.1 == l);
    g.player_mut(o).lands.retain(|&x| x != l);
    g.player_mut(o).perms.push(l);
    let x = g.perm_mut(l);
    x.data.set(DataKey::LandFace, Val::Bool(false));
    x.sick = new;
    let live = x.cd.is_some_and(|c| g.registry.get(c).is_some_and(|i| i.live()));
    if live && !g.hooks.contains(&l) {
        g.hooks.push(l); // the creature's triggers
    }
    g.bf_ver += 1;
    crate::glog!(g, "    the Temple of the Dead transforms into Aclazotz, Deepest Betrayal");
}

// ------------------------------------------------------------------ registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, SPECTER)?.combat_damage = Some(specter_hit);
    let c = r.card(db, ACLAZOTZ)?;
    c.attack = Some(aclazotz_attack);
    c.discard = Some(aclazotz_bat);
    c.self_dies = Some(aclazotz_dies);
    c.land_cols = Some(temple_cols);
    c.land_etb = Some(temple_land_etb);
    c.land_options = Some(temple_options);
    r.card(db, TERGRID)?.hand_options = Some(lantern_options);
    Ok(())
}

// ------------------------------------------------------------------ Tergrid's Lantern
/// **Tergrid's Lantern**, the back face of Tergrid, God of Fright ({3}{B} legendary artifact): `{T}: target player loses 3
/// life unless they sacrifice a nonland permanent of their choice or discard a card`, `{3}{B}: untap it`. The card data
/// holds only front faces, so the Lantern is an engine-made card (`cards::engine_made`), as Harnfel (Birgi's back face) is:
/// the permanent is the Lantern and its `phys` is Tergrid's card, which is what goes to the graveyard, hand or exile when
/// it leaves. Only a person casts it from the hand (a hand option on Tergrid) and activates it (`human/gix.rs`): the AI
/// never casts the back face of Tergrid (policy: it casts the creature, which steals what its opponents discard and
/// sacrifice).
pub const LANTERN: &str = "Tergrid's Lantern";
const TERGRID: &str = "Tergrid, God of Fright // Tergrid's Lantern";

fn lantern_options(g: &mut Game, c: crate::ids::CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || !crate::human::is_human(g, p) || !g.player(p).hand.contains(&c) {
        return Ok(vec![]);
    }
    let Some(l) = g.db.id(LANTERN) else { return Ok(vec![]) };
    let (gn, pips) = crate::engine::mana::cost_of(g, p, l);
    if !crate::engine::mana::can_pay_spell(g, p, c, gn, &pips, false) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.0,
        label: "Tergrid's Lantern ({3}{B}): the back face, a legendary artifact".into(),
        act: Some(Action::Plan { f: lantern_go, arg: c.0 as i64 }),
    }])
}

fn lantern_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    use crate::engine::cast::{castable, on_cast};
    use crate::engine::mana::{can_pay_spell, cost_of, pay_spell};
    use crate::engine::stack::counter_window;
    use crate::engine::zones::{Enter, enter};
    let c = crate::ids::CardId(arg as u16);
    let Some(l) = g.db.id(LANTERN) else { return Ok(false) };
    let (gn, pips) = cost_of(g, p, l);
    if !g.player(p).hand.contains(&c) || !can_pay_spell(g, p, c, gn, &pips, false) || !castable(g, p, l, "hand") {
        return Ok(false);
    }
    remove_card(&mut g.player_mut(p).hand, c);
    pay_spell(g, p, c, gn, &pips, false)?;
    g.player_mut(p).spells_this_turn += 1;
    crate::glog!(g, "  {} casts {LANTERN} (the back face of Tergrid)", g.player(p).name);
    on_cast(g, p, l)?;
    if !counter_window(g, p, l, 3.0, vec![])? {
        g.player_mut(p).gy.push(c); // countered: the card (Tergrid) goes to the graveyard
        return Ok(true);
    }
    let m = enter(g, p, l, Enter { was_cast: true, sick: false, ..Enter::default() })?;
    g.perm_mut(m).phys = Some(c);
    Ok(true)
}

/// the Lantern resolves for `q` (the target player; `p` controls it): q loses 3 life unless it sacrifices a nonland
/// permanent of its choice or discards a card. A person chooses among what it can do; the AI (provisional policy) pays
/// 3 life when its life is over 12, else discards a card worth less than 30, else sacrifices a permanent worth less than
/// 2, else discards, else sacrifices, else loses the life.
pub fn lantern_effect(g: &mut Game, p: PlayerId, q: PlayerId) -> Res {
    if !g.player(q).alive || (q != p && !crate::human::legal::player_targetable(g, q)) {
        return Ok(());
    }
    let cards = crate::engine::values::hand_proper(g, q);
    let perms: Vec<PermId> = g
        .player(q)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf && !x.phased && !x.data.truthy(DataKey::LandFace) && !g.player(q).lands.contains(&m)
        })
        .collect();
    // 0: lose 3 life, 1: sacrifice, 2: discard
    let pick = if crate::human::is_human(g, q) {
        let mut labels = vec!["lose 3 life".to_string()];
        let mut ids = vec![0];
        if !perms.is_empty() {
            labels.push("sacrifice a nonland permanent".into());
            ids.push(1);
        }
        if !cards.is_empty() {
            labels.push("discard a card".into());
            ids.push(2);
        }
        let k = crate::human::choices::choose_one(
            g,
            q,
            "choose",
            "Tergrid's Lantern: you lose 3 life unless you ...",
            &labels,
        )?;
        ids[k]
    } else {
        let worst =
            cards.iter().map(|&c| crate::engine::tutors::card_worth(g, q, c, false)).fold(f64::INFINITY, f64::min);
        let cheap = perms.iter().map(|&m| crate::engine::zones::sac_worth(g, m)).fold(f64::INFINITY, f64::min);
        if g.player(q).life > 12 {
            0
        } else if !cards.is_empty() && worst < 30.0 {
            2
        } else if !perms.is_empty() && cheap < 2.0 {
            1
        } else if !cards.is_empty() {
            2
        } else if !perms.is_empty() {
            1
        } else {
            0
        }
    };
    match pick {
        1 => {
            let m = if crate::human::is_human(g, q) {
                crate::human::cards::pick_perm(
                    g,
                    q,
                    "choose",
                    "Tergrid's Lantern: sacrifice which nonland permanent?",
                    &perms,
                    None,
                )?
                .unwrap_or(perms[0])
            } else {
                crate::engine::zones::min_by(&perms, |m| crate::engine::zones::sac_worth(g, m)).unwrap_or(perms[0])
            };
            crate::glog!(g, "    {} sacrifices {} (Tergrid's Lantern)", g.player(q).name, g.perm(m).name);
            crate::engine::zones::die(g, m, "sac")
        }
        2 => discard_worst(g, q, 1),
        _ => crate::engine::life::lose_life(g, q, 3, Some(p), "other", None),
    }
}
