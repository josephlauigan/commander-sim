//! The cards of the Vivi Ornitier cEDH benchmark list that the simulator lacked or modelled wrongly (part A: the cards
//! and rules; no deck plan). Each works for the AI and for a person.
//!
//! - **Ophidian Eye**: Curiosity with flash (`impls::yshtola`'s trigger).
//! - **Tandem Lookout**: soulbond; the paired creatures draw a card whenever they deal damage to an opponent.
//! - **Niv-Mizzet, Visionary**: noncombat damage your sources deal to opponents draws that many cards.
//! - **Thor, Guardian of Midgard** and **Virtue of Courage**: the same trigger may exile that many cards from your
//!   library, playable this turn. **Embereth Blaze**: Virtue's adventure, 2 damage to any target.

use super::common::aura;
use super::noncombat_damage;
use crate::cards::{CardDb, Colors};
use crate::engine::cast::{castable, on_cast};
use crate::engine::life::{check_state, lose_life};
use crate::engine::mana::{can_pay_spell, pay_spell};
use crate::engine::removal::apply_removal;
use crate::engine::stack::{counter_window, may_window, trigger_window};
use crate::engine::values::{etgh, pval};
use crate::engine::zones::{draw, max_by};
use crate::flow::Res;
use crate::hooks::{Action, Damage, DamageWatch, Opt, Registry, Src};
use crate::human::abilities::Why;
use crate::human::{Target, choices, is_human, legal, mana};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::bulk_white::{soulbond_pair, soulbond_partner};
use crate::state::Game;

pub const VIVI: &str = "Vivi Ornitier";

fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn cname(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

fn pname(g: &Game, p: PlayerId) -> crate::sym::Sym {
    g.player(p).name
}

/// is m a Vivi Ornitier (the host or partner the AI prefers for a damage-to-cards engine)
pub fn is_vivi(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| cname(g, c) == VIVI)
}

fn opponent(g: &Game, p: PlayerId, q: PlayerId) -> bool {
    g.opps(p).any(|x| x == q)
}

// ================================================================== Tandem Lookout
/// soulbond: "you may pair this creature with another unpaired creature when either enters"
fn lookout_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if !live(g, src) || !live(g, m) || owner(g, m) != o || !g.is_creature(m) || soulbond_partner(g, src).is_some() {
        return Ok(());
    }
    let unpaired = |g: &Game, x: PermId| {
        x != src && live(g, x) && owner(g, x) == o && g.is_creature(x) && soulbond_partner(g, x).is_none()
    };
    let cands: Vec<PermId> =
        g.player(o).perms.iter().copied().filter(|&x| (m == src || x == m) && unpaired(g, x)).collect();
    // the AI pairs with Vivi, else a creature that attacks well; otherwise it keeps the Lookout free for Vivi
    let pick = cands.iter().copied().find(|&x| is_vivi(g, x)).or_else(|| {
        let big: Vec<PermId> = cands.iter().copied().filter(|&x| crate::engine::values::epow(g, x) >= 2).collect();
        max_by(&big, |x| pval(g, x))
    });
    if cands.is_empty() || (pick.is_none() && !is_human(g, o)) {
        return Ok(());
    }
    if !trigger_window(g, o, Some(src), "pair (soulbond)", Some(3.0))? || !live(g, src) {
        return Ok(());
    }
    let pick = if is_human(g, o) {
        let now: Vec<PermId> = cands.iter().copied().filter(|&x| unpaired(g, x)).collect();
        crate::human::cards::pick_perm(
            g,
            o,
            "target",
            "Tandem Lookout: pair it with which creature (soulbond)?",
            &now,
            Some("don't pair"),
        )?
    } else {
        pick.filter(|&x| unpaired(g, x))
    };
    if let Some(t) = pick
        && soulbond_partner(g, src).is_none()
    {
        soulbond_pair(g, src, t);
    }
    Ok(())
}

fn lookout_tokens(g: &mut Game, src: Src, p: PlayerId, toks: &[PermId]) -> Res {
    if p != owner(g, src) {
        return Ok(());
    }
    for &t in toks {
        lookout_etb(g, src, p, t)?;
    }
    Ok(())
}

/// is `a` one of the two paired creatures (each has "whenever this creature deals damage to an opponent, draw a card")
fn lookout_pair_has(g: &Game, src: Src, a: PermId) -> bool {
    soulbond_partner(g, src).is_some_and(|o| a == src || a == o)
}

fn lookout_draw(g: &mut Game, src: Src, a: PermId) -> Res {
    let o = owner(g, src);
    let name = g.perm(a).name;
    if !trigger_window(g, o, Some(a), &format!("draw a card ({name} dealt damage, paired)"), Some(4.0))? {
        return Ok(());
    }
    draw(g, o, 1, false)
}

fn lookout_combat(g: &mut Game, src: Src, _p: PlayerId, a: PermId, d: PlayerId, dmg: i32) -> Res {
    if dmg <= 0 || !lookout_pair_has(g, src, a) || !opponent(g, owner(g, src), d) {
        return Ok(());
    }
    lookout_draw(g, src, a)
}

fn lookout_sees(g: &Game, src: Src, hit: &Damage) -> bool {
    hit.source.is_some_and(|a| lookout_pair_has(g, src, a)) && opponent(g, owner(g, src), hit.d)
}

fn lookout_hit(g: &mut Game, src: Src, hit: Damage) -> Res {
    let Some(a) = hit.source else { return Ok(()) };
    lookout_draw(g, src, a)
}

// ================================================================== "a source you control deals noncombat damage"
fn yours_sees(g: &Game, src: Src, hit: &Damage) -> bool {
    hit.actor == Some(owner(g, src)) && opponent(g, owner(g, src), hit.d)
}

/// Niv-Mizzet, Visionary: "you draw that many cards"
fn niv_hit(g: &mut Game, src: Src, hit: Damage) -> Res {
    let o = owner(g, src);
    if !trigger_window(g, o, Some(src), &format!("draw {} cards", hit.n), Some(6.0))? {
        return Ok(());
    }
    draw(g, o, hit.n as u32, false)
}

/// Thor, Virtue of Courage: "you may exile that many cards from the top of your library. You may play those cards this
/// turn." The AI declines only when it would leave itself fewer than three cards to draw.
fn exile_hit(g: &mut Game, src: Src, hit: Damage) -> Res {
    let o = owner(g, src);
    if !is_human(g, o) && g.player(o).library.len() < hit.n as usize + 3 {
        return Ok(());
    }
    if !may_window(g, o, Some(src), &format!("exile {} cards to play this turn", hit.n), Some(5.0))? {
        return Ok(());
    }
    let name = g.perm(src).name;
    exile_to_play(g, o, hit.n as usize, &name);
    Ok(())
}

/// exile the top n cards of p's library, playable this turn (held in the hand, marked: `Player::impulse`)
fn exile_to_play(g: &mut Game, p: PlayerId, n: usize, why: &str) {
    let n = n.min(g.player(p).library.len());
    let top: Vec<CardId> = (0..n).filter_map(|_| g.player_mut(p).library.pop()).collect();
    if top.is_empty() {
        return;
    }
    let pl = g.player_mut(p);
    for &c in &top {
        pl.hand.push(c);
        pl.seen.insert(c);
    }
    pl.impulse.extend(&top);
    let names: Vec<&str> = top.iter().map(|&c| cname(g, c)).collect();
    crate::glog!(g, "    {why} exiles {} (playable this turn)", names.join(", "));
}

// ================================================================== Virtue of Courage // Embereth Blaze
pub const VIRTUE: &str = "Virtue of Courage // Embereth Blaze";
/// an exiled card that stays castable (below the plot and foretell marks of `impulse_long`, above any turn number)
const ADVENTURE_MARK: u32 = u32::MAX / 4;
const BLAZE_COST: (u32, &str) = (1, "R");

/// can p still cast c's adventure: the card in hand is not the one already on its adventure
fn blaze_open(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.player(p).hand.contains(&c) && !g.player(p).adv_done.contains(&c)
}

fn red() -> Colors {
    Colors::from_letters("R")
}

/// Embereth Blaze is cast (paid already) at `t`: 2 damage, then the card is exiled and Virtue may be cast from there
fn blaze_cast(g: &mut Game, p: PlayerId, c: CardId, t: Target) -> Res {
    let Some(i) = g.player(p).hand.iter().position(|&x| x == c) else { return Ok(()) };
    g.player_mut(p).hand.remove(i);
    crate::engine::zones::played_from_hand(g, p, c);
    let what = match t {
        Target::Player(q) => pname(g, q).to_string(),
        Target::Perm(m) => g.perm(m).name.to_string(),
    };
    crate::glog!(g, "  {} casts Embereth Blaze: 2 damage to {what}", pname(g, p));
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    g.resolving += 1; // what the spell triggers waits until it has resolved
    let r = blaze_resolve(g, p, c, t);
    g.resolving -= 1;
    r?;
    check_state(g)?;
    crate::engine::stack::flush_if_idle(g)
}

fn blaze_resolve(g: &mut Game, p: PlayerId, c: CardId, t: Target) -> Res {
    on_cast(g, p, c)?;
    if !counter_window(g, p, c, 2.0, vec![])? {
        g.player_mut(p).gy.push(c);
        return Ok(());
    }
    // a spell whose target is gone on resolution does nothing, and is not exiled on its adventure (CR 608.2b)
    let legal = choices::damage_targets(g, p, red()).contains(&t);
    if !legal {
        g.player_mut(p).gy.push(c);
        return Ok(());
    }
    noncombat_damage::dealing(g, None, |g| match t {
        Target::Player(q) => lose_life(g, q, 2, Some(p), "burn", None),
        Target::Perm(m) if g.is_creature(m) => apply_removal(g, Some(p), m, "dmg2", Some(c)),
        Target::Perm(m) => choices::apply_damage(g, p, Target::Perm(m), 2, "Embereth Blaze", "burn"),
    })?;
    let pl = g.player_mut(p);
    pl.hand.push(c);
    pl.impulse_long.push((c, ADVENTURE_MARK));
    pl.adv_done.push(c);
    Ok(())
}

/// the AI's Blaze: an opponent it kills, else the creature it kills that is worth most (2 or more)
fn blaze_pick(g: &Game, p: PlayerId) -> Option<(Target, f64)> {
    let legal = choices::damage_targets(g, p, red());
    if let Some(q) = g.opps(p).find(|&q| g.player(q).life <= 2 && legal.contains(&Target::Player(q))) {
        return Some((Target::Player(q), 50.0));
    }
    let kills: Vec<PermId> = legal
        .iter()
        .filter_map(|&t| match t {
            Target::Perm(m) if owner(g, m) != p && g.is_creature(m) && etgh(g, m) <= 2 => Some(m),
            _ => None,
        })
        .collect();
    let m = max_by(&kills, |m| pval(g, m)).filter(|&m| pval(g, m) >= 2.0)?;
    Some((Target::Perm(m), 1.0 + pval(g, m) / 2.0))
}

fn blaze_options(g: &mut Game, c: CardId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() && g.active == Some(p)
        || !blaze_open(g, p, c)
        || !castable(g, p, c, "hand")
        || !can_pay_spell(g, p, c, BLAZE_COST.0, BLAZE_COST.1, false)
    {
        return Ok(vec![]);
    }
    let Some((_, utility)) = blaze_pick(g, p) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility,
        label: "Blaze: 2 damage (Virtue's adventure)".into(),
        act: Some(Action::Plan { f: blaze_go, arg: c.0 as i64 }),
    }])
}

fn blaze_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let Some((t, _)) = blaze_pick(g, p) else { return Ok(false) };
    if !blaze_open(g, p, c) || !pay_spell(g, p, c, BLAZE_COST.0, BLAZE_COST.1, false)? {
        return Ok(false);
    }
    blaze_cast(g, p, c, t)?;
    Ok(true)
}

/// a person's Virtue of Courage: which half
fn person_virtue(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if blaze_open(g, p, c) {
        let labels = [
            "cast Virtue of Courage (the enchantment)".to_string(),
            "Embereth Blaze ({1}{R} instant): 2 damage to any target; Virtue can be cast later from exile".to_string(),
        ];
        let prompt = format!("{VIRTUE}: which half?");
        let Some(k) = choices::choose(g, p, "choose", &prompt, &labels, Some("cancel"), None)? else {
            return Ok(None);
        };
        if k == 1 {
            return person_blaze(g, p, c);
        }
    }
    if let Some(why) = legal::check_cast(g, p, c, "hand") {
        return Ok(Some(why));
    }
    crate::human::human::cast(g, p, c, "hand")
}

fn person_blaze(g: &mut Game, p: PlayerId, c: CardId) -> Res<Why> {
    if !castable(g, p, c, "hand") {
        return Ok(Some("Something on the battlefield stops you casting Embereth Blaze right now.".into()));
    }
    if let Some(why) = mana::card_cost_problem(g, p, c, BLAZE_COST.0, BLAZE_COST.1) {
        return Ok(Some(format!("Can't cast Embereth Blaze. {why}")));
    }
    let tg = choices::damage_targets(g, p, red());
    let labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
    let prompt = "Embereth Blaze: deal 2 damage to which target?";
    let Some(k) = choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)? else { return Ok(None) };
    mana::pay_card_from_pool(g, p, c, BLAZE_COST.0, BLAZE_COST.1);
    blaze_cast(g, p, c, tg[k])?;
    Ok(None)
}

// ================================================================== a person's casting
/// does a person cast c through this module's own questions (`person_hand`)
pub fn has_person_hand(g: &Game, c: CardId) -> bool {
    cname(g, c) == VIRTUE
}

/// a person casts c from hand, when this module asks its questions (None: not one of its cards)
pub fn person_hand(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<Why>> {
    Ok(match cname(g, c) {
        VIRTUE => Some(person_virtue(g, p, c)?),
        _ => None,
    })
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    aura(r, db, "Ophidian Eye", &crate::impls::yshtola::CURIOSITY)?;
    let eye = r.card(db, "Ophidian Eye")?;
    eye.combat_damage = Some(crate::impls::yshtola::curiosity);
    eye.damage_opp = Some(crate::impls::yshtola::CURIOSITY_DAMAGE);
    let t = r.card(db, "Tandem Lookout")?;
    t.etb = Some(lookout_etb);
    t.tokens_enter = Some(lookout_tokens);
    t.combat_damage = Some(lookout_combat);
    t.damage_opp = Some(DamageWatch { sees: lookout_sees, run: lookout_hit });
    r.card(db, "Niv-Mizzet, Visionary")?.damage_opp = Some(DamageWatch { sees: yours_sees, run: niv_hit });
    r.card(db, "Thor, Guardian of Midgard")?.damage_opp = Some(DamageWatch { sees: yours_sees, run: exile_hit });
    let v = r.card(db, VIRTUE)?;
    v.damage_opp = Some(DamageWatch { sees: yours_sees, run: exile_hit });
    v.hand_options = Some(blaze_options);
    Ok(())
}
