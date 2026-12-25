//! Card code for the Partial cards of JD's decks that the ability language can't express (card-models PRs, 10-30).
//! Each function says which Oracle sentence it plays; `tests/cards_jd_models.rs` checks them.

use crate::cards::CardDb;
use crate::engine::mana::{can_pay, can_pay_spell, pay, pay_spell};
use crate::engine::stack::{ability_window, trigger_window};
use crate::engine::tutors::card_worth;
use crate::engine::values::{etgh, indestructible, pval, threat, untargetable};
use crate::engine::zones::Enter;
use crate::engine::zones::{draw, min_by};
use crate::flow::Res;
use crate::hooks::{Action, AltCost, Assign, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::{Ctx, DataKey, Game, Val};
use crate::sym::{Sym, intern};

// ------------------------------------------------------------------ Baleful Mastery (Sauron)
const BALEFUL: &str = "Baleful Mastery";

/// "You may pay {1}{B} rather than pay this spell's mana cost."
fn baleful_ok(g: &Game, p: PlayerId, _c: CardId, _spell: Option<CardId>) -> bool {
    can_pay_spell(g, p, _c, 1, "B", false)
}

/// pays {1}{B} and remembers it for the resolution ("if the {1}{B} cost was paid, an opponent draws a card")
fn baleful_pay(g: &mut Game, p: PlayerId, _c: CardId, _spell: Option<CardId>) -> Res<bool> {
    if !pay_spell(g, p, _c, 1, "B", false)? {
        return Ok(false);
    }
    let st = g.turn_stamp();
    g.player_mut(p).flag_turn.insert(intern("baleful_alt"), st);
    Ok(true)
}

/// an opponent's card: about half a card of ours. The AI takes the cheap cost only when {3}{B} can't be paid
/// (altcost::use_alt)
const BALEFUL_ALT: AltCost = AltCost { ok: baleful_ok, pay: baleful_pay, lost: |_, _, _, _| 0.5 };

/// "If the {1}{B} cost was paid, an opponent draws a card. Exile target creature or planeswalker." The opponent who
/// draws is the one the caster fears least; then the compiled exile resolves
fn baleful_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let st = g.turn_stamp();
    if g.player_mut(p).flag_turn.shift_remove("baleful_alt") == Some(st) {
        let opps: Vec<PlayerId> = g.opps(p).collect();
        // a person names the opponent ("an opponent draws a card": the caster's choice)
        let picked = if crate::human::is_human(g, p) && opps.len() > 1 {
            let labels: Vec<String> = opps.iter().map(|&q| g.player(q).name.to_string()).collect();
            let prompt = "Baleful Mastery: which opponent draws a card?";
            crate::human::choices::choose(g, p, "choose", prompt, &labels, None, None)?.map(|k| opps[k])
        } else {
            None
        };
        if let Some(q) = picked.or_else(|| min_by(&opps, |q| threat(g, p, q))) {
            crate::glog!(
                g,
                "  {} paid {{1}}{{B}} for Baleful Mastery: {} draws a card",
                g.player(p).name,
                g.player(q).name
            );
            draw(g, q, 1, false)?;
        }
    }
    crate::dsl::resolve_spell(g, p, c, ctx)?;
    Ok("gy")
}

// ------------------------------------------------------------------ Dragonlord Ojutai (The Ur-Dragon)
const OJUTAI: &str = "Dragonlord Ojutai";

/// "Dragonlord Ojutai has hexproof as long as it's untapped."
fn ojutai_hexproof(g: &Game, src: Src, m: PermId, kw: Sym) -> bool {
    kw == "hexproof" && m == src && !g.perm(src).tapped
}

/// "Whenever Dragonlord Ojutai deals combat damage to a player, look at the top three cards of your library. Put one
/// of them into your hand and the rest on the bottom of your library in any order." The AI keeps the card worth most
/// (tutors::card_worth); a person picks
fn ojutai_hit(g: &mut Game, src: Src, p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if a != src || p != g.perm(src).owner {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "look at the top three, one to hand", None)? {
        return Ok(());
    }
    let n = g.player(p).library.len().min(3);
    if n == 0 {
        return Ok(());
    }
    let top: Vec<CardId> = (0..n).map(|_| g.player_mut(p).library.pop().unwrap()).collect();
    let k = if crate::human::is_human(g, p) {
        let labels: Vec<String> = top.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
        let pr = "Dragonlord Ojutai: put which card into your hand? (the rest go to the bottom)";
        crate::human::choices::choose(g, p, "choose", pr, &labels, None, None)?.unwrap_or(0)
    } else {
        let w: Vec<f64> = top.iter().map(|&c| card_worth(g, p, c, false)).collect();
        (0..n).max_by(|&i, &j| w[i].total_cmp(&w[j]).then(j.cmp(&i))).unwrap_or(0)
    };
    let pl = g.player_mut(p);
    pl.hand.push(top[k]);
    for (i, &c) in top.iter().enumerate() {
        if i != k {
            pl.library.insert(0, c);
        }
    }
    pl.stat("jr_ojutai_digs", 1);
    crate::glog!(g, "  Dragonlord Ojutai: {} takes one of the top three", g.player(p).name);
    Ok(())
}

// ------------------------------------------------------------------ Leyline of the Guildpact (Arzakon deck)
const LEYLINE: &str = "Leyline of the Guildpact";

/// Leyline has no ability of its own that fires: the statics ("each nonland permanent you control is all colors",
/// "lands you control are every basic land type") are read by `chars::leyline` and `mana::granted_cols_for`. A card with
/// code is listed in `g.hooks`, which is what those reads scan; this slot answers "no" to every keyword
fn leyline_inert(_g: &Game, _src: Src, _m: PermId, _kw: Sym) -> bool {
    false
}

/// "If this card is in your opening hand, you may begin the game with it on the battlefield": it leaves the hand and
/// enters without being cast. False if p has no Leyline in hand.
fn begin_with_leyline(g: &mut Game, p: PlayerId) -> Res<bool> {
    let Some(c) = g.db.id(LEYLINE).filter(|c| g.player(p).hand.contains(c)) else { return Ok(false) };
    g.player_mut(p).hand.retain(|&x| x != c);
    crate::engine::zones::enter(g, p, c, Enter { sick: false, ..Default::default() })?;
    g.player_mut(p).stat("jr_leyline_opening", 1);
    crate::glog!(g, "  {} begins the game with Leyline of the Guildpact on the battlefield", g.player(p).name);
    Ok(true)
}

/// The "opening hand" clauses of the cards that have one, for an AI seat once its mulligans are done (`turn::setup_game`,
/// the mulligan oracle). The AI always begins with Leyline of the Guildpact (a free permanent that fixes every colour);
/// Gemstone Caverns follows. A person is asked by `opening_hand_person`.
pub fn opening_hand_actions(g: &mut Game, p: PlayerId) {
    let _ = begin_with_leyline(g, p);
    caverns_opening(g, p);
}

/// A person who kept an opening hand with Leyline of the Guildpact in it is asked whether to begin with it on the
/// battlefield (practice mode, right after the mulligan). Gemstone Caverns is not offered: a person plays it from hand.
pub fn opening_hand_person(g: &mut Game, p: PlayerId) -> Res {
    if !crate::human::is_human(g, p) || !g.db.id(LEYLINE).is_some_and(|c| g.player(p).hand.contains(&c)) {
        return Ok(());
    }
    if crate::human::choices::yes_no(g, p, "Leyline of the Guildpact: begin the game with it on the battlefield?")? {
        begin_with_leyline(g, p)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ Gemstone Caverns (Thanos)
const CAVERNS: &str = "Gemstone Caverns";

/// "If this card is in your opening hand and you're not the starting player, you may begin the game with Gemstone
/// Caverns on the battlefield with a luck counter on it. If you do, exile a card from your hand." Called for each AI
/// seat once its mulligans are done (`turn::setup_game`; seat 0 starts). The AI always does it (a free land that
/// makes any colour, for its worst card: the card it would put on the bottom of a mulligan)
pub fn caverns_opening(g: &mut Game, p: PlayerId) {
    if p.index() == 0 {
        return;
    }
    let Some(c) = g.db.id(CAVERNS).filter(|c| g.player(p).hand.contains(c)) else { return };
    let pl = g.player_mut(p);
    pl.hand.retain(|&x| x != c);
    let l = g.add_land(p, c, false);
    g.perm_mut(l).data.set(DataKey::Counters, Val::Int(1));
    if let Some(x) = crate::engine::turn::bottom_pick(g, p) {
        let pl = g.player_mut(p);
        pl.hand.retain(|&y| y != x);
        pl.exile.push(x);
    }
    g.player_mut(p).stat("jr_caverns_opening", 1);
    crate::glog!(g, "  {} begins the game with Gemstone Caverns (a luck counter), exiling a card", g.player(p).name);
}

// ------------------------------------------------------------------ Buster Sword (Cloud)
const BUSTER: &str = "Buster Sword";

/// the spell in hand Buster Sword would cast free for `dmg` damage: a permanent spell, or an instant or sorcery
/// worth casting free (t0_stella::free_worth); the highest mana value first, then the card worth most
fn buster_pick(g: &Game, p: PlayerId, dmg: i32) -> Option<CardId> {
    g.player(p)
        .hand
        .iter()
        .copied()
        .filter(|&x| {
            let d = g.db.get(x);
            !d.land && (d.cmc as i32) <= dmg && (d.perm || crate::impls::t0_stella::free_worth(g, p, x).is_some())
        })
        .filter(|&x| !g.cast_checks() || crate::engine::cast::castable(g, p, x, "hand"))
        .max_by(|&a, &b| {
            let k = |x: CardId| g.db.get(x).cmc as f64 * 3.0 + card_worth(g, p, x, false) * 0.01;
            k(a).total_cmp(&k(b))
        })
}

/// "Whenever equipped creature deals combat damage to a player, draw a card, then you may cast a spell from your
/// hand with mana value less than or equal to that damage without paying its mana cost." (The +3/+2 and equip {2}
/// are compiled.) A person picks the spell, or none
fn buster_hit(g: &mut Game, src: Src, p: PlayerId, a: PermId, _d: PlayerId, dmg: i32) -> Res {
    if g.perm(src).attached != Some(a) || g.perm(src).owner != p {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "draw a card, then a free spell", None)? {
        return Ok(());
    }
    draw(g, p, 1, false)?;
    let pick = if crate::human::is_human(g, p) {
        let cs: Vec<CardId> = g
            .player(p)
            .hand
            .iter()
            .copied()
            .filter(|&x| !g.db.get(x).land && (g.db.get(x).cmc as i32) <= dmg)
            .collect();
        let labels: Vec<String> = cs.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
        let pr = format!("Buster Sword: cast a spell with mana value {dmg} or less free?");
        crate::human::choices::choose(g, p, "choose", &pr, &labels, Some("none"), None)?.map(|k| cs[k])
    } else {
        buster_pick(g, p, dmg)
    };
    let Some(x) = pick else { return Ok(()) };
    g.player_mut(p).hand.retain(|&y| y != x);
    g.player_mut(p).stat("jr_buster_free", 1);
    if g.db.get(x).perm {
        g.last_x = 0;
        crate::glog!(g, "    {} casts {} free (Buster Sword)", g.player(p).name, g.db.get(x).name);
        crate::engine::cast::cast_card(g, p, x, "lib", Ctx::default())?;
    } else {
        crate::impls::t0_stella::free_cast(g, p, x, false)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ Nicol Bolas, the Ravager (The Ur-Dragon)
const RAVAGER: &str = "Nicol Bolas, the Ravager";
/// the back face: the card data's double-faced entry, made a 7-loyalty planeswalker with the Arisen's abilities by its
/// override (data/card_overrides.toml)
pub const ARISEN: &str = "Nicol Bolas, the Ravager // Nicol Bolas, the Arisen";

/// "{4}{U}{B}{R}: Exile Nicol Bolas, then return him to the battlefield transformed under his owner's control.
/// Activate only as a sorcery." The AI flips him in its main phase when it can pay: a 7-loyalty walker that draws two
/// a turn is worth more than the 4/4 body
fn bolas_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    let copy = x.token || x.phys.is_some(); // a token or a card that is a copy has no front face to turn over
    if post.is_none() || g.active != Some(p) || x.owner != p || x.phased || copy || !can_pay(g, p, 4, "UBR", false) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 4.5,
        label: "Nicol Bolas transforms".into(),
        act: Some(Action::Ability { src, f: bolas_flip, arg: 0 }),
    }])
}

pub fn bolas_flip(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !g.perm(src).on_bf || g.perm(src).owner != p || !can_pay(g, p, 4, "UBR", false) {
        return Ok(false);
    }
    let Some(back) = g.db.id(ARISEN) else { return Ok(false) };
    pay(g, p, 4, "UBR", false)?;
    g.player_mut(p).stat("jr_bolas_flip", 1);
    crate::glog!(g, "  {} activates Nicol Bolas: exile him, return him transformed", g.player(p).name);
    // (a copy by a person's Rings of Brighthearth / Peter Parker's Camera does it first; the ability itself then finds
    // Bolas gone, as the rules have it: the new object is not the one it was to exile)
    crate::engine::stack::ability_run(
        g,
        p,
        Some(src),
        None,
        "exile Nicol Bolas, return him transformed",
        None,
        None,
        |g| {
            if !g.perm(src).on_bf {
                return Ok(());
            }
            if !g.perm(src).can_transform() {
                return crate::engine::zones::exile_perm(g, src); // a copy stays in exile
            }
            let front = g.perm(src).cd;
            crate::engine::zones::leave(g, src)?;
            let m = crate::engine::zones::enter(g, p, back, Enter::default())?;
            // a transformed card is its front face in every other zone: if the Arisen leaves, the creature card goes there
            g.perm_mut(m).phys = front;
            crate::engine::zones::exiled_from_bf(g, src, Some(m))?; // the front face was exiled (Soulherder, Syr Vondam)
            crate::glog!(g, "    Nicol Bolas, the Arisen enters with 7 loyalty");
            Ok(())
        },
    )?;
    Ok(true)
}

// ------------------------------------------------------------------ Tinder Wall (Thanos)
const TINDER: &str = "Tinder Wall";

/// "{R}, Sacrifice this creature: It deals 2 damage to target creature it's blocking." Once blocks are declared: the
/// AI pays {R} when the attacker it blocks has 2 toughness or less and is worth killing (a person is asked). The
/// attacker stays blocked. (The other ability, sacrifice: {R}{R}, is compiled.)
fn tinder_blocks(g: &mut Game, src: Src, _p: PlayerId, _atk: &[PermId], d: PlayerId, assign: &mut Assign) -> Res {
    if g.perm(src).owner != d || !g.perm(src).on_bf {
        return Ok(());
    }
    let Some(&(a, _)) = assign.iter().find(|x| x.1 == src) else { return Ok(()) };
    if !g.perm(a).on_bf || !can_pay(g, d, 0, "R", false) || untargetable(g, a) {
        return Ok(());
    }
    let go = if crate::human::is_human(g, d) {
        let pr = format!("Tinder Wall: pay {{R}} and sacrifice it for 2 damage to {}?", g.perm(a).name);
        let labels = vec!["yes".to_string(), "no".to_string()];
        crate::human::choices::choose(g, d, "choose", &pr, &labels, None, None)? == Some(0)
    } else {
        etgh(g, a) <= 2 && !indestructible(g, a) && pval(g, a) >= 2.0
    };
    if !go {
        return Ok(());
    }
    pay(g, d, 0, "R", false)?;
    let cd = g.perm(src).cd;
    crate::engine::zones::die(g, src, "sac")?;
    g.player_mut(d).stat("jr_tinder_wall", 1);
    if ability_window(g, d, None, "Tinder Wall: 2 damage to the creature it blocks", None, Some(a))? && g.perm(a).on_bf
    {
        crate::engine::removal::apply_removal(g, Some(d), a, "dmg2", cd)?;
    }
    Ok(())
}
// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, BALEFUL)?;
    c.alt_cost = Some(BALEFUL_ALT);
    c.resolve = Some(baleful_resolve);
    let c = r.card(db, OJUTAI)?;
    c.grant_kw = Some(ojutai_hexproof);
    c.combat_damage = Some(ojutai_hit);
    r.card(db, BUSTER)?.combat_damage = Some(buster_hit);
    r.card(db, LEYLINE)?.grant_kw = Some(leyline_inert);
    r.card(db, RAVAGER)?.options = Some(bolas_options);
    r.card(db, TINDER)?.blocks = Some(tinder_blocks);
    Ok(())
}

// ------------------------------------------------------------------ Ugin's Binding
const BINDING: &str = "Ugin's Binding";

/// "Whenever you cast a colorless spell with mana value 7 or greater, you may exile this card from your graveyard. When
/// you do, return each nonland permanent you don't control to its owner's hand." Each copy in p's graveyard triggers
pub(crate) fn binding_from_gy(g: &mut Game, p: PlayerId, c: CardId) -> Res {
    let d = g.db.get(c);
    let x = match &g.cur_cast {
        Some((cc, ctx, _)) if *cc == c => ctx.x * d.xcount as i32,
        _ => 0,
    };
    if !d.colors.is_empty() || d.cmc as i32 + x < 7 {
        return Ok(());
    }
    let bindings: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| &*g.db.get(c).name == BINDING).collect();
    for b in bindings {
        // the AI: worth it for a permanent worth taking back, or for several
        let theirs: Vec<f64> = g.opps(p).flat_map(|q| g.player(q).perms.iter().map(|&m| pval(g, m))).collect();
        if !crate::human::is_human(g, p) && theirs.len() < 2 && !theirs.iter().any(|&v| v >= 4.0) {
            continue;
        }
        let ask = "Ugin's Binding: exile it from your graveyard to return each nonland permanent you don't control?";
        if !crate::engine::stack::may_window_ask(g, p, None, "Ugin's Binding", Some(7.0), ask)? {
            continue;
        }
        let Some(i) = g.player(p).gy.iter().position(|&x| x == b) else { continue };
        let card = g.player_mut(p).gy.remove(i);
        g.player_mut(p).exile.push(card);
        crate::glog!(g, "  {} exiles Ugin's Binding from the graveyard", g.player(p).name);
        crate::engine::removal::apply_wipe(g, p, "rift", Some(card), &Ctx::default())?;
    }
    Ok(())
}
