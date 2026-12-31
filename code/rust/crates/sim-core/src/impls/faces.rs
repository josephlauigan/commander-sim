//! The halves of split cards and the spells of adventure cards. Each is a card definition of its own
//! (`cards::engine_made`), and the spell on the stack is that definition: its name, types, mana value and colours are
//! what counters, Chalice of the Void and cast triggers see (CR 709.3a, 715.4). In every other zone the card is the
//! printed one (`real`).
//!
//! `Ctx::mode` says which face is cast: "adventure", "invent", "tear", "malice", "explosion"; anything else is the front.

use crate::cards::{CardDb, Types};
use crate::engine::values::ptypes;
use crate::flow::Res;
use crate::hooks::Registry;
use crate::ids::{CardId, PlayerId};
use crate::state::{Ctx, Game};
use crate::sym::Sym;

/// (face, card)
pub const FACES: [(&str, &str); 12] = [
    ("Embereth Blaze", "Virtue of Courage // Embereth Blaze"),
    ("Petty Theft", "Brazen Borrower // Petty Theft"),
    ("Fertile Footsteps", "Beanstalk Giant // Fertile Footsteps"),
    ("Faith & Grief", "Ishgard, the Holy See // Faith & Grief"),
    ("Invert", "Invert // Invent"),
    ("Invent", "Invert // Invent"),
    ("Wear", "Wear // Tear"),
    ("Tear", "Wear // Tear"),
    ("Spite", "Spite // Malice"),
    ("Malice", "Spite // Malice"),
    ("Expansion", "Expansion // Explosion"),
    ("Explosion", "Expansion // Explosion"),
];

/// the `impulse_long` mark of a card exiled on an adventure: a permission that does not end
pub const ADVENTURE_MARK: u32 = u32::MAX / 4;

/// the card a face belongs to (any other card: itself)
pub fn real(g: &Game, c: CardId) -> CardId {
    let name = &*g.db.get(c).name;
    FACES.iter().find(|f| f.0 == name).and_then(|f| g.db.id(f.1)).unwrap_or(c)
}

/// the face named `name`
pub fn face(g: &Game, name: &str) -> CardId {
    g.db.id(name).expect("every face is an engine-made card (cards::engine_made)")
}

/// the two halves of split card c
pub fn halves(g: &Game, c: CardId) -> Option<[CardId; 2]> {
    let name = &*g.db.get(c).name;
    let mut h = FACES.iter().skip(4).filter(|f| f.1 == name).map(|f| face(g, f.0));
    Some([h.next()?, h.next()?])
}

/// the adventure of card c, if it has one
pub fn adventure_of(g: &Game, c: CardId) -> Option<CardId> {
    let name = &*g.db.get(c).name;
    FACES.iter().take(4).find(|f| f.1 == name).map(|f| face(g, f.0))
}

/// the spell c is on the stack, cast with these choices
pub fn cast_as(g: &Game, c: CardId, ctx: &Ctx) -> CardId {
    let mode = ctx.mode;
    let name = match &*g.db.get(c).name {
        // fused (its second target was named as it was cast, CR 702.102): both halves, so the card itself
        "Wear // Tear" if !ctx.perms.is_empty() => return c,
        "Invert // Invent" => {
            if mode == Some("invent") {
                "Invent"
            } else {
                "Invert"
            }
        }
        "Spite // Malice" => {
            if mode == Some("malice") {
                "Malice"
            } else {
                "Spite"
            }
        }
        "Expansion // Explosion" => {
            if mode == Some("explosion") {
                "Explosion"
            } else {
                "Expansion"
            }
        }
        "Wear // Tear" => {
            let enchantment_only = |m| {
                let t = ptypes(g, m);
                t.has(Types::ENCHANTMENT) && !t.has(Types::ARTIFACT)
            };
            if mode == Some("tear") || mode.is_none() && ctx.target.is_some_and(enchantment_only) {
                "Tear"
            } else {
                "Wear"
            }
        }
        _ => return adventure_of(g, c).filter(|_| mode == Some("adventure")).unwrap_or(c),
    };
    face(g, name)
}

/// an adventure that resolved: its card is exiled, and its owner may cast it (the permanent half) later. The exiled card
/// is held in the hand with an impulse mark, as other castable exiled cards are.
pub fn to_adventure(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx, zone: Sym) {
    let card = real(g, c);
    let o = crate::engine::cast::gy_of(ctx, p);
    let pl = g.player_mut(o);
    // (p != o: its controller is not its owner, after a Commandeer or a cast from another player's deck. The permission
    // is the controller's, CR 715.3d, which a card in another player's hand cannot say: nobody gets it)
    if zone == "gy" || ctx.exile_after || ctx.gy_exile || p != o {
        pl.exile.push(card);
        return;
    }
    pl.hand.push(card);
    pl.impulse_long.push((card, ADVENTURE_MARK));
    pl.adv_done.push(card);
}

/// card c left the adventure (cast, or put into a graveyard): its adventure may be cast again later
pub fn leave_adventure(g: &mut Game, p: PlayerId, c: CardId) {
    let pl = g.player_mut(p);
    if pl.adv_done.contains(&c) {
        pl.adv_done.retain(|&x| x != c);
        pl.impulse_long.retain(|&x| x != (c, ADVENTURE_MARK));
    }
}

/// Petty Theft: "Return target nonland permanent an opponent controls to its owner's hand."
fn theft_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    let legal = crate::engine::removal::legal_targets(g, p, "bounce", "nl", false, Some(c));
    let Some(t) = ctx.target.filter(|t| legal.contains(t)) else {
        crate::glog!(g, "    Petty Theft fizzles (no legal target)");
        return Ok("gy");
    };
    crate::engine::removal::apply_removal(g, Some(p), t, "bounce", Some(c))?;
    Ok("adventure")
}

/// Faith & Grief: "Return up to two target artifact and/or enchantment cards from your graveyard to your hand." With
/// no target it resolves; with every target gone it does not (CR 608.2b)
fn faith_resolve(g: &mut Game, p: PlayerId, _c: CardId, ctx: &Ctx) -> Res<Sym> {
    let mut any = false;
    for &x in &ctx.cards {
        if let Some(i) = g.player(p).gy.iter().position(|&y| y == x) {
            g.player_mut(p).gy.remove(i);
            g.player_mut(p).hand.push(x);
            any = true;
        }
    }
    if !any && !ctx.cards.is_empty() {
        crate::glog!(g, "    Faith & Grief fizzles (no legal target)");
        return Ok("gy");
    }
    Ok("adventure")
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, "Faith & Grief")?.resolve = Some(faith_resolve);
    r.card(db, "Petty Theft")?.resolve = Some(theft_resolve);
    Ok(())
}
