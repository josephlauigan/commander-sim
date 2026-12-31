//! The Thraximundar deck's four spells: Exhume, Cornered by Black Mages, Impulse and Phyrexian Metamorph. Every AI number
//! here is a PROVISIONAL named constant: no sim has tuned it (JD 2026-12-11: no sims for the new decks until they are
//! modelled). A person makes every choice the Oracle text gives them.
//!
//! - **Exhume** ({1}{B} sorcery): "Each player puts a creature card from their graveyard onto the battlefield." Each
//!   player chooses in APNAP order (CR 101.4), a later chooser seeing the earlier choices (the choices are logged); a
//!   player with no creature card in their graveyard chooses nothing; it is not optional. Every chosen card leaves its
//!   graveyard first, then they all enter at the same moment (`zones::enter_together`, CR 603.6a: each one's enters
//!   triggers see the others), and the enters triggers go on the stack in APNAP order when Exhume finishes. A person picks
//!   from every creature card in their own graveyard; an AI seat takes the one worth most on the battlefield (`reanimate::bval`, commander included).
//! - **Cornered by Black Mages** ({1}{B}{B} sorcery): "Target opponent sacrifices a creature of their choice. Create a 0/1
//!   black Wizard creature token with 'Whenever you cast a noncreature spell, this token deals 1 damage to each opponent.'"
//!   The edict is the compiled one (`dsl::resolve_spell`); the token is Kuja's Wizard token (`DataKey::KujaWiz`,
//!   `kuja::wizard_pings`, run when a noncreature spell is cast).
//! - **Impulse** ({1}{U} instant): "Look at the top four cards of your library. Put one of them into your hand and the rest
//!   on the bottom of your library in any order." The AI keeps the card worth most and bottoms the rest in the order they
//!   were; a person picks the card and then the order.
//! - **Phyrexian Metamorph** ({3}{U/P} artifact creature): "You may have this creature enter as a copy of any artifact or
//!   creature on the battlefield, except it's an artifact in addition to its other types." A replacement effect
//!   (`enter_copy`). A person may copy any artifact or creature on the battlefield (a commander and a card-backed token
//!   too) or decline, and then it enters as a 0/0 and dies. The AI copies the creature or artifact worth most (`pval`; never
//!   a commander). The {U/P} is paid with {U} or 2 life by the cast (`engine::mana`, `human::legal::phyrexian_ways`).

use crate::ai::reanimate::bval;
use crate::cards::{CardDb, Colors, Types};
use crate::engine::tutors::card_worth;
use crate::engine::values::{ptypes, pval};
use crate::engine::zones::{Enter, Tokens, enter_together, make_tokens, max_by};
use crate::flow::Res;
use crate::hooks::Registry;
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::partials::remove_card;
use crate::state::{CopyExc, CopyOf, Ctx, DataKey, Game, Val};
use crate::sym::Sym;
use crate::tag::Tag;

pub const EXHUME: &str = "Exhume";
pub const CORNERED: &str = "Cornered by Black Mages";
pub const IMPULSE: &str = "Impulse";
pub const METAMORPH: &str = "Phyrexian Metamorph";

// ------------------------------------------------------------------ the AI's numbers (all PROVISIONAL)
/// the AI casts Exhume when its best creature card is worth at least this much more than any opponent's best
const EXHUME_MIN_EDGE: f64 = 3.0;
/// ... and is worth at least this much
const EXHUME_MIN_WORTH: f64 = 4.0;
/// the cast priority when both hold (0 otherwise: it waits)
const EXHUME_PRIO: i32 = 55;

fn pname(g: &Game, p: PlayerId) -> Sym {
    g.player(p).name
}

fn cname(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

// ================================================================== Exhume
/// the creature cards in q's graveyard
fn exhume_cards(g: &Game, q: PlayerId) -> Vec<CardId> {
    g.player(q).gy.iter().copied().filter(|&c| g.db.get(c).creature).collect()
}

/// what the best creature card in q's graveyard is worth on the battlefield, 0 with none: `reanimate::bval` (the
/// reanimation target value: its bomb rating, else its power). `card_worth` is what a card is worth in a hand (a mana dork
/// outranks Grave Titan there), so it is not the measure for a card that goes straight onto the battlefield.
fn exhume_best(g: &Game, q: PlayerId) -> f64 {
    exhume_cards(g, q).into_iter().map(|c| bval(g, q, c)).fold(0.0, f64::max)
}

/// the AI casts Exhume when its own best creature card beats every opponent's best by `EXHUME_MIN_EDGE` and is worth
/// `EXHUME_MIN_WORTH`; never with no creature card of its own
fn exhume_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    let own = exhume_best(g, p);
    let theirs = g.opps(p).filter(|&q| g.player(q).alive).map(|q| exhume_best(g, q)).fold(0.0, f64::max);
    if !exhume_cards(g, p).is_empty() && own >= EXHUME_MIN_WORTH && own - theirs >= EXHUME_MIN_EDGE {
        EXHUME_PRIO
    } else {
        0
    }
}

/// "Each player puts a creature card from their graveyard onto the battlefield."
fn exhume_resolve(g: &mut Game, _p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    // 1. the choices, in APNAP order: each seen by the next (101.4)
    let mut picks: Vec<(PlayerId, CardId)> = vec![];
    for q in crate::engine::zones::apnap_players(g) {
        if !g.player(q).alive {
            continue;
        }
        let cards = exhume_cards(g, q);
        if cards.is_empty() {
            continue;
        }
        let pick = if crate::human::is_human(g, q) {
            let labels: Vec<String> = cards.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
            let prompt = "Exhume: put which creature card from your graveyard onto the battlefield?";
            let k = crate::human::choices::choose_one(g, q, "choose", prompt, &labels)?;
            cards[k]
        } else {
            max_by(&cards, |c| bval(g, q, c)).unwrap_or(cards[0])
        };
        crate::glog!(g, "  Exhume: {} chooses {}", pname(g, q), cname(g, pick));
        picks.push((q, pick));
    }
    // 2. every chosen card leaves its graveyard before any of them enters
    for &(q, c) in &picks {
        remove_card(&mut g.player_mut(q).gy, c);
    }
    // 3. they enter at the same moment, each under its owner's control; a commander card stays the commander
    let items: Vec<(PlayerId, CardId, Enter)> = picks.iter().map(|&(q, c)| (q, c, Enter::default())).collect();
    let made = enter_together(g, &items)?;
    for (&(q, c), &m) in picks.iter().zip(&made) {
        if g.perm(m).on_bf && g.player(q).is_commander(c) {
            g.perm_mut(m).is_cmd = true;
        }
    }
    Ok("gy")
}

// ================================================================== Cornered by Black Mages
/// "Target opponent sacrifices a creature of their choice." (the compiled edict) "Create a 0/1 black Wizard creature token
/// with 'Whenever you cast a noncreature spell, this token deals 1 damage to each opponent.'" (Kuja's token)
fn cornered_resolve(g: &mut Game, p: PlayerId, c: CardId, ctx: &Ctx) -> Res<Sym> {
    crate::dsl::resolve_spell(g, p, c, ctx)?;
    if g.over || !g.player(p).alive {
        return Ok("gy");
    }
    let spec = Tokens { color: Some(Colors::from_letters("B")), types: vec!["wizard"], ..Tokens::new(1, 0) };
    let spec = Tokens { tgh: Some(1), ..spec };
    for m in make_tokens(g, p, spec)? {
        g.perm_mut(m).data.set(DataKey::KujaWiz, Val::Bool(true));
    }
    Ok("gy")
}

// ================================================================== Impulse
/// "Look at the top four cards of your library. Put one of them into your hand and the rest on the bottom of your library
/// in any order."
fn impulse_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let n = g.player(p).library.len().min(4);
    if n == 0 {
        return Ok("gy");
    }
    let top: Vec<CardId> = (0..n).map(|_| g.player_mut(p).library.pop().unwrap()).collect(); // top first
    let (k, rest) = if crate::human::is_human(g, p) {
        let labels: Vec<String> = top.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
        let prompt = "Impulse: put which card into your hand? (the rest go to the bottom)";
        let k = crate::human::choices::choose_one(g, p, "choose", prompt, &labels)?;
        let left: Vec<CardId> = top.iter().enumerate().filter(|&(i, _)| i != k).map(|(_, &c)| c).collect();
        let rest = if left.len() > 1 {
            // the order they go to the bottom in: the first picked is the highest of them, the last the very bottom
            let prompt = "Impulse: put the rest on the bottom of your library in what order?";
            crate::human::choices::pick_cards(g, p, &left, left.len(), prompt, "choose")?
        } else {
            left
        };
        (k, rest)
    } else {
        let k = max_by(&(0..n).collect::<Vec<usize>>(), |i| card_worth(g, p, top[i], false)).unwrap_or(0);
        let rest: Vec<CardId> = top.iter().enumerate().filter(|&(i, _)| i != k).map(|(_, &c)| c).collect();
        (k, rest) // their order as they were
    };
    let pl = g.player_mut(p);
    pl.hand.push(top[k]);
    for c in rest {
        pl.library.insert(0, c); // each below the last: the first in `rest` is the highest of the bottom cards
    }
    crate::glog!(g, "  Impulse: {} takes one of the top {} cards", pname(g, p), n);
    Ok("gy")
}

// ================================================================== Phyrexian Metamorph
/// the artifacts and creatures on the battlefield a person may copy: any, on any side, not phased out (a token that is a
/// card's copy too; a token with no card behind it has no card to copy, proposed limit T1-L7)
fn metamorph_options(g: &Game) -> Vec<PermId> {
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&x| {
            let y = g.perm(x);
            y.on_bf && !y.phased && y.cd.is_some() && (g.is_creature(x) || ptypes(g, x).has(Types::ARTIFACT))
        })
        .collect()
}

/// the permanents the AI copies from: the person's set, but not a commander and not an unentered Clone card
fn metamorph_ai_options(g: &Game) -> Vec<PermId> {
    metamorph_options(g)
        .into_iter()
        .filter(|&x| {
            let y = g.perm(x);
            let c = y.cd.unwrap();
            let d = g.db.get(c);
            !g.player(y.owner).is_commander(c)
                && (g.is_creature(x) || crate::engine::values::ptypes(g, x).has(Types::ARTIFACT))
                && !d.tag(Tag::Clone)
        })
        .collect()
}

/// "You may have this creature enter as a copy of any artifact or creature on the battlefield, except it's an artifact in
/// addition to its other types." Declining (or nothing to copy) is a 0/0 Metamorph as itself: it dies as it enters.
fn metamorph_copy(g: &mut Game, p: PlayerId, c: CardId) -> Option<CopyOf> {
    let chosen = if crate::human::is_human(g, p) {
        let cands = metamorph_options(g);
        let prompt = "Phyrexian Metamorph: enter as a copy of which artifact or creature?";
        crate::human::cards::pick_perm(g, p, "target", prompt, &cands, Some("don't copy")).ok()?
    } else {
        let cands = metamorph_ai_options(g);
        max_by(&cands, |x| pval(g, x))
    };
    let Some(t) = chosen else {
        crate::glog!(g, "    Phyrexian Metamorph enters as itself, a 0/0");
        return Some(CopyOf { cd: c, exc: CopyExc { pt: Some((0, 0)), ..CopyExc::default() } });
    };
    crate::glog!(g, "    Phyrexian Metamorph enters as a copy of {}", g.perm(t).name);
    // the copiable values are the chosen permanent's, with its own copy exceptions (a token's power and toughness, colour
    // and types, CR 707.9b), and an artifact in addition; what only lasts a while (`revert_to`) is not a copiable value
    let o = g.perm(t).exc;
    let exc = CopyExc { add_types: o.add_types.union(Types::ARTIFACT), revert_to: None, ..o };
    Some(CopyOf { cd: g.perm(t).cd?, exc: crate::engine::zones::copy_exc(g, t, exc) })
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, EXHUME)?;
    c.resolve = Some(exhume_resolve);
    c.prio = Some(exhume_prio);
    r.card(db, CORNERED)?.resolve = Some(cornered_resolve);
    r.card(db, IMPULSE)?.resolve = Some(impulse_resolve);
    r.card(db, METAMORPH)?.enter_copy = Some(metamorph_copy);
    Ok(())
}
