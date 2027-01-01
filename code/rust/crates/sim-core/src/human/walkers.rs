//! Practice mode: the loyalty abilities of eight planeswalkers whose choices the AI's code used to make for a person
//! (walker-fixes task). A person's walker comes from a `cards::walker(...)` entry, which replaces the walker's whole
//! generic list, so each entry here lists every loyalty ability the card has (ultimates included). Each asks what the
//! Oracle text lets the person choose BEFORE the loyalty is paid (a cancelled choice costs nothing), then carries the
//! effect out after the ability resolves, reusing the AI's resolution code where it is right.
//!
//! - **Karn Liberated**: +4 the player (any, you included) who exiles a card from their hand, -3 the permanent to exile,
//!   -14 restart (the AI's, read as a win).
//! - **Ugin, the Ineffable**: +1 (the AI's; the person is shown the card exiled face down), -3 the coloured permanent.
//! - **Karn, Scion of Urza**: +1 (the AI's: an opponent, an AI seat, chooses; the log names both cards), -1 which card with
//!   a silver counter, -2 the Construct.
//! - **Karn, the Great Creator**: +1 the noncreature artifact that becomes a creature until your next turn (or none),
//!   -2 the artifact card in exile to take.
//! - **Teferi, Time Raveler**: +1 (no effect here), -3 the artifact, creature or enchantment to bounce (or none), then draw.
//! - **Wrenn and Six**: +1 the land card to take back (or none), -1 the target of the damage, -7 the emblem.
//! - **Tyvar, Jubilant Brawler**: +1 the creature to untap (any player's, or none), -2 the creature card to return after
//!   the mill, or none (asked as it resolves).
//! - **Arzakon**: +2 the target of the 3 damage (any player, creature, planeswalker or battle but Arzakon itself), -3 and -7
//!   ask nothing.
//! - **Venser, the Sojourner**: +2 the permanent you own to exile until the next end step, -1 (the AI's creatures-can't-be-
//!   blocked flag, which a person never got), -8 the emblem.
//! - **Liliana of the Veil**: +1 (the AI's: a person chooses their discard), -2 the target player (any, you included),
//!   -6 the target player (any, you included), then the piles (split them yourself, one answer per permanent, or the
//!   AI's value-balanced split; the target picks the pile it sacrifices).
//! - **Elspeth, Knight-Errant**: +1 the Soldier, +1 the creature that gets +3/+3 and flying (asked once, before the
//!   loyalty is paid; legal again, and any ward paid, as the ability resolves), -8 the emblem.
//! - **Liliana, the Last Hope**: +1 the creature that gets -2/-1 until your next turn, or none (asked once, before the
//!   loyalty is paid; legal again, and any ward paid, as the ability resolves), -2 the creature card to return after the
//!   mill, or none (asked as it resolves), -7 the emblem.
//!
//! Never reached for an AI seat: `cards::abilities` is only asked for a person's permanent.

use super::abilities::PermAbility;
use super::cards::{Ready, go, go_at, loyalty, perms_of, pick, pick_perm, players_of, pname, walker, walker_run};
use super::{Target, choices, legal};
use crate::cards::Types;
use crate::engine::chars::card_types;
use crate::engine::values::{colors_of, untargetable};
use crate::flow::Res;
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::lili_last_hope as lh;
use crate::impls::rules;
use crate::impls::yoshimaru_p7 as emp;
use crate::state::{DataKey, Game, Val};

/// the abilities of p's walker m named `nm` that this file provides, or None
pub fn abilities(nm: &str) -> Option<Vec<PermAbility>> {
    Some(match nm {
        "Karn Liberated" => walker(&[
            (4, "target player exiles a card from their hand", karn_lib_plus),
            (-3, "exile target permanent", karn_lib_minus3),
            (
                -14,
                "restart the game, leaving in exile the cards exiled with Karn; put them onto the battlefield",
                karn_lib_ult,
            ),
        ]),
        "Ugin, the Ineffable" => walker(&[
            (1, "exile the top card of your library face down and look at it; create a 2/2 Spirit", ugin_plus),
            (-3, "destroy target permanent that's one or more colors", ugin_minus3),
        ]),
        "Karn, Scion of Urza" => walker(&[
            (
                1,
                "reveal the top two cards; an opponent chooses one for your hand, the other is exiled with a silver counter",
                karn_su_plus,
            ),
            (-1, "put a card you own with a silver counter on it from exile into your hand", karn_su_minus1),
            (
                -2,
                "create a 0/0 Construct artifact creature token (+1/+1 for each artifact you control)",
                karn_su_minus2,
            ),
        ]),
        "Karn, the Great Creator" => walker(&[
            (
                1,
                "until your next turn, up to one target noncreature artifact becomes an artifact creature",
                karn_gc_plus,
            ),
            (-2, "choose a face-up artifact card you own in exile; put it into your hand", karn_gc_minus2),
        ]),
        "Teferi, Time Raveler" => walker(&[
            (1, "until your next turn, you may cast sorcery spells as though they had flash", ttr_plus),
            (
                -3,
                "return up to one target artifact, creature, or enchantment to its owner's hand; draw a card",
                ttr_minus3,
            ),
        ]),
        "Wrenn and Six" => walker(&[
            (1, "return up to one target land card from your graveyard to your hand", w6_plus),
            (-1, "1 damage to any target", w6_minus1),
            (-7, "emblem: instant and sorcery cards in your graveyard have retrace", w6_minus7),
        ]),
        "Venser, the Sojourner" => walker(&[
            (2, "exile target permanent you own; it returns at the beginning of the next end step", venser_plus2),
            (-1, "creatures can't be blocked this turn", venser_minus1),
            (-8, "emblem: whenever you cast a spell, exile target permanent", venser_minus8),
        ]),
        "Elspeth, Knight-Errant" => walker(&[
            (1, "Create a 1/1 white Soldier creature token.", elspeth_soldier),
            (1, "Target creature gets +3/+3 and gains flying until end of turn.", elspeth_pump),
            (
                -8,
                "You get an emblem with \"Artifacts, creatures, enchantments, and lands you control have indestructible.\"",
                elspeth_emblem,
            ),
        ]),
        "Liliana, the Last Hope" => walker(&[
            (1, "up to one target creature gets -2/-1 until your next turn", lh_plus),
            (-2, "mill two cards, then you may return a creature card from your graveyard to your hand", lh_minus2),
            (
                -7,
                "you get an emblem with \"At the beginning of your end step, create X 2/2 black Zombie creature tokens, where X is two plus the number of Zombies you control.\"",
                lh_minus7,
            ),
        ]),
        "Tyvar, Jubilant Brawler" => walker(&[
            (1, "untap up to one target creature", tyvar_plus),
            (
                -2,
                "mill three cards, then you may return a creature card with mana value 2 or less from your graveyard to the battlefield",
                tyvar_minus,
            ),
        ]),
        "The Wandering Emperor" => walker(&[
            (
                1,
                "put a +1/+1 counter on up to one target creature. It gains first strike until end of turn.",
                emperor_plus,
            ),
            (-1, "create a 2/2 white Samurai creature token with vigilance.", emperor_samurai),
            (-2, "exile target tapped creature. You gain 2 life.", emperor_minus2),
        ]),
        "Arzakon" => walker(&[
            (2, "3 damage to any other target", arzakon_plus),
            (-3, "create a Black Lotus token", arzakon_minus3),
            (
                -7,
                "each player shuffles their hand and graveyard into their library, then draws seven cards",
                arzakon_minus7,
            ),
        ]),
        "Liliana of the Veil" => walker(&[
            (1, "each player discards a card", lotv_plus),
            (-2, "target player sacrifices a creature", lotv_minus2),
            (
                -6,
                "separate all permanents target player controls into two piles; that player sacrifices all permanents in the pile of their choice",
                lotv_minus6,
            ),
        ]),
        "Sorin, Vengeful Bloodlord" => {
            let mut v = walker(&[(2, "1 damage to target player or planeswalker", sorin_plus)]);
            v.push(super::abilities::ability(
                "-X: return target creature card with mana value X from your graveyard to the battlefield; it is a Vampire in addition to its other types",
                sorin_minus_x,
            ));
            v
        }
        _ => return None,
    })
}

/// a plain message to the person at p (no-op for an AI seat)
pub(crate) fn tell_info(g: &Game, p: PlayerId, text: &str) {
    if let Some(h) = super::human_of(g, p) {
        h.tell(p, crate::sym::intern("info"), text);
    }
}

/// every permanent p may target (lands included): on the table, not phased, an opponent's hexproof and shroud respected,
/// and `keep`
fn permanents(g: &Game, p: PlayerId, keep: impl Fn(&Game, PermId) -> bool) -> Vec<PermId> {
    let mut out = vec![];
    for q in g.players.iter().filter(|q| q.alive) {
        for &m in q.perms.iter().chain(q.lands.iter()) {
            let x = g.perm(m);
            if !x.on_bf || x.phased || (q.id != p && untargetable(g, m)) || !keep(g, m) {
                continue;
            }
            out.push(m);
        }
    }
    out
}

fn is_artifact(g: &Game, m: PermId) -> bool {
    card_types(g, m).has(Types::ARTIFACT)
}

/// the permanent the person picks from `cands`; None: they cancelled (`optional`: "no target" is an answer too)
fn pick_one(g: &Game, p: PlayerId, prompt: &str, cands: &[PermId], optional: bool) -> Res<Option<PermId>> {
    pick_perm(g, p, "target", prompt, cands, Some(if optional { "no target" } else { "cancel" }))
}

// ------------------------------------------------------------------ Tyvar, Jubilant Brawler
fn tyvar_plus(g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    let legal = move |g: &Game, x: PermId| {
        g.is_creature(x) && crate::engine::choice::perm_legal(g, p, Some(m), x, &|_, _| true)
    };
    let cands = permanents(g, p, legal);
    let t = if cands.is_empty() { None } else { pick_one(g, p, "Tyvar +1: untap which creature?", &cands, true)? };
    go(move |g| {
        if let Some(t) = t
            && legal(g, t)
            && (g.perm(t).owner == p || crate::engine::ward::pay_ward(g, p, t)?)
        {
            g.perm_mut(t).tapped = false;
            crate::glog!(g, "    Tyvar untaps {}", g.perm(t).name);
        }
        Ok(())
    })
}

/// -2: mill three, then the person may return a creature card of mana value 2 or less (one just milled too)
fn tyvar_minus(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| {
        lh::hold_triggers(g, |g| {
            crate::engine::zones::mill(g, p, 3)?;
            let cands: Vec<CardId> =
                g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).creature && g.db.get(c).cmc <= 2).collect();
            if cands.is_empty() {
                return Ok(());
            }
            let labels: Vec<String> = cands.iter().map(|&c| choices::card_label(g, c)).collect();
            let prompt = "Tyvar -2: return which creature card from your graveyard to the battlefield?";
            if let Some(k) = choices::choose(g, p, "choose", prompt, &labels, Some("return none"), None)? {
                let c = cands[k];
                g.player_mut(p).gy.retain(|&x| x != c);
                crate::glog!(g, "    Tyvar returns {}", g.db.get(c).name);
                crate::engine::zones::enter(g, p, c, Default::default())?;
            }
            Ok(())
        })
    })
}
// ------------------------------------------------------------------ Karn Liberated
fn karn_lib_plus(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let ps = crate::engine::values::target_players(g, p, crate::cards::Colors::NONE);
    let labels: Vec<String> = ps
        .iter()
        .map(|&q| {
            format!(
                "{}{} ({} card(s) in hand)",
                pname(g, q),
                if q == p { " (you)" } else { "" },
                crate::engine::values::hand_count(g, q)
            )
        })
        .collect();
    let Some(k) = choices::choose(
        g,
        p,
        "target",
        "Karn Liberated +4: which player exiles a card from their hand?",
        &labels,
        Some("cancel"),
        None,
    )?
    else {
        return Ok(Ready::Cancel);
    };
    let q = ps[k];
    let target = vec![Target::Player(q)];
    go_at(
        target,
        true,
        |_, _| false,
        move |g, ts| {
            let Some(&q) = players_of(ts).first() else { return Ok(()) };
            let hand = g.player(q).hand.clone();
            if hand.is_empty() {
                crate::glog!(g, "    {} has no card in hand to exile", pname(g, q));
                return Ok(());
            }
            // the target player chooses: a person picks, an AI seat gives up the card it wants least
            let c = if super::is_human(g, q) {
                choices::pick_cards(g, q, &hand, 1, "Karn Liberated: exile which card from your hand?", "choose")?[0]
            } else {
                crate::engine::zones::min_by(&hand, |c| crate::engine::tutors::card_worth(g, q, c, false))
                    .unwrap_or(hand[0])
            };
            let pl = g.player_mut(q);
            let Some(i) = pl.hand.iter().position(|&x| x == c) else { return Ok(()) };
            pl.hand.remove(i);
            if pl.is_commander(c) {
                pl.set_cmd_zone(c, true); // a commander may go to the command zone instead
            } else {
                pl.exile.push(c);
            }
            crate::glog!(g, "    Karn Liberated: {} exiles {} from their hand", pname(g, q), g.db.get(c).name);
            Ok(())
        },
    )
}

fn karn_lib_minus3(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let cands = permanents(g, p, |_, _| true);
    let Some(t) = pick_one(g, p, "Karn Liberated -3: exile which permanent?", &cands, false)? else {
        return Ok(Ready::Cancel);
    };
    go_at(
        vec![Target::Perm(t)],
        false,
        |_, _| true,
        move |g, ts| {
            for t in perms_of(ts) {
                crate::engine::removal::apply_removal(g, Some(p), t, "exile", None)?;
            }
            Ok(())
        },
    )
}

fn karn_lib_ult(_g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    go(move |g| (crate::impls::rules::KARN_ULT.eff)(g, p, m))
}

// ------------------------------------------------------------------ Ugin, the Ineffable
fn ugin_plus(_g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    go(move |g| {
        if let Some(&c) = g.player(p).library.last() {
            tell_info(g, p, &format!("Ugin, the Ineffable: you look at {}, exiled face down.", g.db.get(c).name));
        }
        crate::impls::karn_cards::ugin_plus(g, p, m)
    })
}

fn ugin_minus3(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let cands = permanents(g, p, |g, m| !colors_of(g, m).is_empty());
    if cands.is_empty() {
        return Ok(Ready::Why("There is no permanent of one or more colors to target.".into()));
    }
    let Some(t) = pick_one(g, p, "Ugin, the Ineffable -3: destroy which permanent?", &cands, false)? else {
        return Ok(Ready::Cancel);
    };
    let coloured = |g: &Game, n: PermId| !colors_of(g, n).is_empty();
    go_at(vec![Target::Perm(t)], false, coloured, move |g, ts| {
        for t in perms_of(ts) {
            crate::engine::removal::apply_removal(g, Some(p), t, "destroy", None)?;
        }
        Ok(())
    })
}

// ------------------------------------------------------------------ Karn, Scion of Urza
/// +1: the top two cards are revealed and an opponent (an AI seat: it gives you the card you want less) chooses which one
/// you get; the person is told both cards before it is done, and the log names the one each way
fn karn_su_plus(_g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    go(move |g| {
        let names: Vec<String> =
            g.player(p).library.iter().rev().take(2).map(|&c| g.db.get(c).name.to_string()).collect();
        if !names.is_empty() {
            tell_info(g, p, &format!("Karn, Scion of Urza: you reveal {}.", names.join(" and ")));
        }
        crate::impls::karn_engines::karn_plus(g, p, m)
    })
}

fn karn_su_minus1(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let cs = g.player(p).exile.silver();
    if cs.is_empty() {
        return Ok(Ready::Why("You own no card with a silver counter on it in exile.".into()));
    }
    let labels: Vec<String> = cs.iter().map(|&c| choices::card_label(g, c)).collect();
    let Some(k) =
        pick(g, p, "target", "Karn, Scion of Urza -1: put which card with a silver counter into your hand?", &labels)?
    else {
        return Ok(Ready::Cancel);
    };
    let c = cs[k];
    go(move |g| {
        // the object with the counter (not an older copy of the same card)
        let at = g.player(p).exile.entries().position(|(x, o)| x == c && o.silver);
        if let Some(i) = at {
            let pl = g.player_mut(p);
            pl.exile.remove(i);
            pl.hand.push(c);
            pl.seen.insert(c);
            crate::glog!(g, "    Karn returns {} from exile", g.db.get(c).name);
        }
        Ok(())
    })
}

fn karn_su_minus2(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| crate::impls::karn_engines::make_construct(g, p))
}

// ------------------------------------------------------------------ Karn, the Great Creator
fn karn_gc_plus(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let cands = permanents(g, p, |g, m| is_artifact(g, m) && !g.is_creature(m));
    let t = if cands.is_empty() {
        None
    } else {
        pick_one(
            g,
            p,
            "Karn, the Great Creator +1: which noncreature artifact becomes a creature until your next turn?",
            &cands,
            true,
        )?
    };
    let artifact = |g: &Game, n: PermId| is_artifact(g, n) && !g.is_creature(n);
    go_at(t.map(Target::Perm).into_iter().collect(), false, artifact, move |g, ts| {
        let Some(&t) = perms_of(ts).first() else { return Ok(()) };
        let mv = crate::engine::values::mv_of(g, t) as i32;
        let x = g.perm_mut(t);
        let (pw, tg) = (x.pow, x.tgh);
        x.data.set(DataKey::Anim, Val::Bool(true));
        x.pow = mv;
        x.tgh = mv;
        g.karn_anim.push((p, t, pw, tg));
        g.bf_ver += 1;
        crate::glog!(
            g,
            "    {} becomes a {mv}/{mv} artifact creature until {}'s next turn",
            g.perm(t).name,
            pname(g, p)
        );
        crate::engine::life::check_state(g)
    })
}

/// the start of p's turn: what p's Karn, the Great Creator animated is an ordinary artifact again
pub fn karn_revert(g: &mut Game, p: PlayerId) {
    if g.karn_anim.is_empty() {
        return;
    }
    let (mine, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut g.karn_anim).into_iter().partition(|e| e.0 == p);
    g.karn_anim = rest;
    for (_, m, pw, tg) in mine {
        if g.perm(m).on_bf && g.perm(m).data.truthy(DataKey::Anim) {
            let x = g.perm_mut(m);
            x.data.set(DataKey::Anim, Val::Bool(false));
            x.pow = pw;
            x.tgh = tg;
        }
    }
    g.bf_ver += 1;
}

fn karn_gc_minus2(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    // "from outside the game" (the sideboard) isn't modeled: the face-up artifact cards you own in exile
    let cs: Vec<CardId> =
        g.player(p).exile.iter().copied().filter(|&c| g.db.get(c).types.has(Types::ARTIFACT)).collect();
    if cs.is_empty() {
        return Ok(Ready::Why("You own no face-up artifact card in exile (a sideboard isn't modeled).".into()));
    }
    let labels: Vec<String> = cs.iter().map(|&c| choices::card_label(g, c)).collect();
    let Some(k) = choices::choose(
        g,
        p,
        "target",
        "Karn, the Great Creator -2: put which artifact card from exile into your hand?",
        &labels,
        Some("none"),
        None,
    )?
    else {
        return go(|_| Ok(())); // "you may": the loyalty is paid, nothing is taken
    };
    let c = cs[k];
    go(move |g| {
        let pl = g.player_mut(p);
        if pl.exile.take(c) {
            pl.hand.push(c);
            pl.seen.insert(c);
            crate::glog!(g, "    Karn takes {} from exile", g.db.get(c).name);
        }
        Ok(())
    })
}

// ------------------------------------------------------------------ Teferi, Time Raveler
fn ttr_plus(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| {
        crate::impls::doomsday::teferi_plus(g, p, _m)?;
        super::auto_note(
            g,
            p,
            "Teferi, Time Raveler +1: until your next turn you may cast sorcery spells as though they had flash.",
        );
        Ok(())
    })
}

fn ttr_minus3(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let cands = permanents(g, p, |g, m| {
        let t = card_types(g, m);
        g.is_creature(m) || t.has(Types::ARTIFACT) || t.has(Types::ENCHANTMENT)
    });
    let t = if cands.is_empty() {
        None
    } else {
        pick_one(
            g,
            p,
            "Teferi, Time Raveler -3: return which artifact, creature or enchantment to its owner's hand?",
            &cands,
            true,
        )?
    };
    let kinds = |g: &Game, n: PermId| {
        let t = card_types(g, n);
        g.is_creature(n) || t.has(Types::ARTIFACT) || t.has(Types::ENCHANTMENT)
    };
    go_at(t.map(Target::Perm).into_iter().collect(), false, kinds, move |g, ts| {
        for t in perms_of(ts) {
            crate::engine::removal::apply_removal(g, Some(p), t, "bounce", None)?;
        }
        crate::engine::zones::draw(g, p, 1, false)
    })
}

// ------------------------------------------------------------------ Wrenn and Six
fn w6_plus(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let ls: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).land).collect();
    let c = if ls.is_empty() {
        None
    } else {
        let labels: Vec<String> = ls.iter().map(|&c| choices::card_label(g, c)).collect();
        choices::choose(
            g,
            p,
            "target",
            "Wrenn and Six +1: return which land card from your graveyard to your hand?",
            &labels,
            Some("no target"),
            None,
        )?
        .and_then(|k| ls.get(k).copied())
    };
    Ok(Ready::Grave(
        c.map(|c| (c, p)).into_iter().collect(),
        Box::new(move |g, now| {
            for &(c, _) in now {
                let pl = g.player_mut(p);
                if let Some(i) = pl.gy.iter().position(|&x| x == c) {
                    pl.gy.remove(i);
                    pl.hand.push(c);
                    crate::glog!(g, "    Wrenn and Six returns {} to hand", g.db.get(c).name);
                }
            }
            Ok(())
        }),
    ))
}

fn w6_minus1(g: &mut Game, p: PlayerId, src: PermId) -> Res<Ready> {
    let tg = choices::damage_targets(g, p, Default::default());
    if tg.is_empty() {
        return Ok(Ready::Why("There is no target for the damage.".into()));
    }
    let labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
    let Some(k) = pick(g, p, "target", "Wrenn and Six -1: 1 damage to which target?", &labels)? else {
        return Ok(Ready::Cancel);
    };
    let t = tg[k];
    go_at(vec![t], true, crate::engine::stack::rule::creature_or_walker, move |g, ts| {
        for &t in ts {
            choices::apply_damage_by(g, p, t, 1, "Wrenn and Six", "burn", choices::by(g, Some(src)))?;
        }
        Ok(())
    })
}

fn w6_minus7(_g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    go(move |g| crate::impls::legends::w6_ult(g, p, m))
}

// ------------------------------------------------------------------ Arzakon
/// +2: the target (a player, creature, planeswalker or battle other than Arzakon), asked before the loyalty is paid; the
/// damage goes through the AI's `ping`, which checks again that the target is still legal as the ability resolves
fn arzakon_plus(g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    use crate::impls::model_gaps_a4::Tgt;
    let tg = crate::impls::arzakon::plus_targets(g, p, m);
    if tg.is_empty() {
        return Ok(Ready::Why("There is no target for the damage.".into()));
    }
    let labels: Vec<String> = tg.iter().map(|&t| legal::describe_target(g, p, t.target())).collect();
    let Some(k) = pick(g, p, "target", "Arzakon +2: 3 damage to which other target?", &labels)? else {
        return Ok(Ready::Cancel);
    };
    let other = move |g: &Game, n: PermId| {
        let all = crate::impls::arzakon::plus_targets(g, p, m);
        all.iter().any(|t| matches!(t, Tgt::Perm(x) if *x == n))
    };
    go_at(vec![tg[k].target()], true, other, move |g, ts| {
        for &t in ts {
            let t = match t {
                Target::Perm(x) => Tgt::Perm(x),
                Target::Player(q) => Tgt::Player(q),
            };
            crate::impls::model_gaps_a4::ping(g, p, m, t, 3)?;
        }
        Ok(())
    })
}

fn arzakon_minus3(_g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    go(move |g| crate::impls::arzakon::lotus_token(g, p, m))
}

fn arzakon_minus7(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| crate::impls::t6_blue::twister_all(g, p))
}

// ------------------------------------------------------------------ Venser, the Sojourner
fn venser_plus2(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let cands = permanents(g, p, |g, m| g.perm(m).owner == p);
    let Some(t) = pick_one(g, p, "Venser, the Sojourner +2: exile which permanent you own?", &cands, false)? else {
        return Ok(Ready::Cancel);
    };
    go_at(
        vec![Target::Perm(t)],
        false,
        move |g, n| g.perm(n).owner == p,
        move |g, ts| {
            let Some(&t) = perms_of(ts).first() else { return Ok(()) };
            let (cd, token, name) = (g.perm(t).cd, g.perm(t).token, g.perm(t).name);
            crate::engine::zones::exile_perm(g, t)?;
            match cd {
                Some(cd) if !token => {
                    // back under its owner's control at the beginning of the next end step
                    g.eot_returns.push((p, cd));
                    crate::glog!(g, "    Venser exiles {name} until the beginning of the next end step");
                }
                _ => crate::glog!(g, "    Venser exiles {name} (a token: it is gone for good)"),
            }
            Ok(())
        },
    )
}

fn venser_minus1(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| {
        g.player_mut(p).unbl_all = Some(g.turn_stamp());
        crate::glog!(g, "    creatures can't be blocked this turn (Venser)");
        Ok(())
    })
}

fn venser_minus8(_g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    go(move |g| crate::impls::alela::venser_emblem(g, p, m))
}

// ------------------------------------------------------------------ The Wandering Emperor
/// +1: up to one target creature (any player's): asked before the loyalty is paid; "no target" still pays it
fn emperor_plus(g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    let cands = permanents(g, p, |g, x| emp::emp_legal(g, p, m, x));
    if cands.is_empty() {
        return go(|_| Ok(()));
    }
    let prompt = "The Wandering Emperor +1: put a +1/+1 counter on up to one target creature (it gains first strike)";
    let Some(t) = pick_one(g, p, prompt, &cands, true)? else { return go(|_| Ok(())) };
    go_at(
        vec![Target::Perm(t)],
        false,
        move |g, n| emp::emp_legal(g, p, m, n),
        move |g, ts| {
            // a ward on it is paid or the ability is countered
            for t in perms_of(ts) {
                if crate::engine::ward::pay_ward(g, p, t)? {
                    emp::emp_plus(g, p, t)?;
                }
            }
            Ok(())
        },
    )
}

fn emperor_samurai(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| emp::emp_samurai(g, p).map(|_| ()))
}

/// -2: target tapped creature, any player's (your own included): exiled, and you gain 2 life
fn emperor_minus2(g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    let cands = permanents(g, p, |g, x| g.perm(x).tapped && emp::emp_legal(g, p, m, x));
    if cands.is_empty() {
        return Ok(Ready::Why("There is no tapped creature to target.".into()));
    }
    let Some(t) = pick_one(g, p, "The Wandering Emperor -2: exile which tapped creature?", &cands, false)? else {
        return Ok(Ready::Cancel);
    };
    let tapped = move |g: &Game, n: PermId| g.perm(n).tapped && emp::emp_legal(g, p, m, n);
    go_at(vec![Target::Perm(t)], false, tapped, move |g, ts| {
        // a target that is no longer a tapped creature it may target fizzles the whole ability: no life either
        for t in perms_of(ts) {
            crate::engine::removal::apply_removal(g, Some(p), t, "exile", None)?;
            if !g.perm(t).on_bf {
                crate::engine::life::gain(g, p, 2)?;
            }
        }
        Ok(())
    })
}

// ------------------------------------------------------------------ Liliana of the Veil
/// +1: each player discards a card (the AI's resolution: a person is asked what to discard)
fn lotv_plus(_g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    go(move |g| crate::impls::t3::lotv_plus(g, p, m))
}

/// the target player (any, you included) the person picks for Liliana's -2 or -6, before the loyalty is paid (None:
/// cancelled)
fn lotv_target(g: &mut Game, p: PlayerId, prompt: &str) -> Res<Option<PlayerId>> {
    let ps = crate::engine::values::target_players(g, p, crate::cards::Colors::from_letters("B"));
    let labels: Vec<String> =
        ps.iter().map(|&q| format!("{}{}", pname(g, q), if q == p { " (you)" } else { "" })).collect();
    Ok(choices::choose(g, p, "target", prompt, &labels, Some("cancel"), None)?.map(|k| ps[k]))
}

/// -2: the person picks the target player (any, you included) before the loyalty is paid; that player sacrifices a
/// creature of their choice (a person is asked, an AI seat sacrifices the one it values least)
fn lotv_minus2(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let Some(q) = lotv_target(g, p, "Liliana of the Veil -2: which player sacrifices a creature?")? else {
        return Ok(Ready::Cancel);
    };
    go_at(
        vec![Target::Player(q)],
        true,
        |_, _| false,
        move |g, ts| {
            for q in players_of(ts) {
                crate::engine::zones::edict(g, q, false)?;
            }
            Ok(())
        },
    )
}

/// -6: the person picks the target player (any, you included) before the loyalty is paid. As it resolves they may
/// separate the piles themselves (one answer per permanent) or leave it to the AI's value-balanced split; the target,
/// a person or an AI seat, picks the pile it sacrifices.
fn lotv_minus6(g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    let Some(q) = lotv_target(g, p, "Liliana of the Veil -6: which player separates their permanents into two piles?")?
    else {
        return Ok(Ready::Cancel);
    };
    go_at(
        vec![Target::Player(q)],
        true,
        |_, _| false,
        move |g, ts| {
            let Some(&q) = players_of(ts).first() else { return Ok(()) };
            let stuff = rules::stuff_of(g, q);
            let own =
                stuff.len() >= 2 && choices::yes_no(g, p, "Separate the piles yourself? (no: balanced by value)")?;
            let piles = if own {
                let (mut a, mut b) = (vec![], vec![]);
                for s in stuff {
                    let labels = vec!["Pile 1".to_string(), "Pile 2".to_string()];
                    let prompt = format!("Liliana of the Veil -6: {} goes in which pile?", rules::stuff_list(g, &[s]));
                    if choices::choose_one(g, p, "choose", &prompt, &labels)? == 0 { a.push(s) } else { b.push(s) }
                }
                (a, b)
            } else {
                rules::lotv_piles(g, q)
            };
            rules::lotv_ult_at(g, p, q, piles)
        },
    )
}

// ------------------------------------------------------------------ Sorin, Vengeful Bloodlord
const SORIN: &str = "Sorin, Vengeful Bloodlord";

/// +2: 1 damage to a player (you included) or a planeswalker the person picks
fn sorin_plus(g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    let tg: Vec<Target> = choices::damage_targets(g, p, colors_of(g, m))
        .into_iter()
        .filter(|t| match t {
            Target::Player(_) => true,
            Target::Perm(x) => card_types(g, *x).has(Types::PLANESWALKER),
        })
        .collect();
    if tg.is_empty() {
        return Ok(Ready::Why("There is no player or planeswalker to target.".into()));
    }
    let labels: Vec<String> = tg.iter().map(|&x| legal::describe_target(g, p, x)).collect();
    let Some(k) =
        pick(g, p, "target", "Sorin, Vengeful Bloodlord +2: 1 damage to which player or planeswalker?", &labels)?
    else {
        return Ok(Ready::Cancel);
    };
    let walker = |g: &Game, n: PermId| card_types(g, n).has(Types::PLANESWALKER);
    go_at(vec![tg[k]], true, walker, move |g, ts| {
        let by = choices::by(g, Some(m));
        for &t in ts {
            choices::apply_damage_by(g, p, t, 1, SORIN, "burn", by)?;
        }
        Ok(())
    })
}

/// -X: the person picks the creature card (its mana value is X, up to Sorin's loyalty) before the loyalty is paid
fn sorin_minus_x(g: &mut Game, p: PlayerId, m: PermId) -> Res<super::abilities::Why> {
    if let Some(why) = loyalty(g, p, m, 0) {
        return Ok(Some(why)); // sorcery timing, once a turn
    }
    let l = g.perm(m).loyalty.unwrap_or(0);
    let cands = crate::impls::sorin::candidates(g, p, None, l);
    if cands.is_empty() {
        return Ok(Some(format!("You have no creature card with mana value {l} or less in your graveyard.")));
    }
    let labels: Vec<String> =
        cands.iter().map(|&c| format!("{} (X={})", choices::card_label(g, c), g.db.get(c).cmc)).collect();
    let Some(k) = choices::choose(
        g,
        p,
        "target",
        "Sorin, Vengeful Bloodlord -X: return which creature card to the battlefield?",
        &labels,
        Some("cancel"),
        None,
    )?
    else {
        return Ok(None);
    };
    let (c, x) = (cands[k], g.db.get(cands[k]).cmc as i32);
    // the first call is the chosen card; a copy of the ability (Rings of Brighthearth) chooses anew among the same mana value
    let first = std::cell::Cell::new(true);
    let eff = move |g: &mut Game, p: PlayerId, _m: PermId| -> Res<Ready> {
        let pick_c = if first.replace(false) {
            c
        } else {
            let cs = crate::impls::sorin::candidates(g, p, Some(x), x);
            if cs.is_empty() {
                return Ok(Ready::Now);
            }
            let labels: Vec<String> = cs.iter().map(|&c| choices::card_label(g, c)).collect();
            match choices::choose(
                g,
                p,
                "target",
                "Sorin, Vengeful Bloodlord -X: return which creature card to the battlefield?",
                &labels,
                Some("cancel"),
                None,
            )? {
                Some(k) => cs[k],
                None => return Ok(Ready::Now),
            }
        };
        Ok(Ready::Grave(
            vec![(pick_c, p)],
            Box::new(move |g, now| {
                for &(c, _) in now {
                    crate::impls::sorin::return_as_vampire(g, p, c)?;
                }
                Ok(())
            }),
        ))
    };
    walker_run(g, p, m, -x, "return a creature card from your graveyard to the battlefield as a Vampire", &eff)
}

// ------------------------------------------------------------------ Elspeth, Knight-Errant
use crate::impls::vondam_elspeth as elspeth;

fn elspeth_soldier(_g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    go(move |g| elspeth::soldier(g, p, m))
}

/// +1: the person picks the creature (any player's that Elspeth may target) before the loyalty is paid
fn elspeth_pump(g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    let cands = permanents(g, p, |g, x| elspeth::pump_legal(g, p, m, x));
    if cands.is_empty() {
        return Ok(Ready::Why("There is no creature to target.".into()));
    }
    let Some(t) = pick_one(g, p, "Elspeth, Knight-Errant +1: which creature gets +3/+3 and flying?", &cands, false)?
    else {
        return Ok(Ready::Cancel);
    };
    go_at(
        vec![Target::Perm(t)],
        false,
        move |g, n| elspeth::pump_legal(g, p, m, n),
        move |g, ts| {
            // a ward on it is paid or the ability is countered
            for t in perms_of(ts) {
                if crate::engine::ward::pay_ward(g, p, t)? {
                    elspeth::pump(g, t);
                }
            }
            Ok(())
        },
    )
}

// ------------------------------------------------------------------ Liliana, the Last Hope
/// +1: the person picks up to one creature (any controller's that Liliana may target) before the loyalty is paid
fn lh_plus(g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    let cands = permanents(g, p, |g, x| lh::plus_legal(g, p, m, x));
    let t = if cands.is_empty() {
        None
    } else {
        pick_one(g, p, "Liliana, the Last Hope +1: which creature gets -2/-1 until your next turn?", &cands, true)?
    };
    let legal = move |g: &Game, n: PermId| lh::plus_legal(g, p, m, n);
    go_at(t.map(Target::Perm).into_iter().collect(), false, legal, move |g, ts| match perms_of(ts).first() {
        // a ward on it is paid or the ability is countered
        Some(&t) => lh::plus_resolve(g, p, m, t),
        None => Ok(()),
    })
}

/// -2: mill two cards, then the person may return a creature card from their graveyard (one just milled too)
fn lh_minus2(_g: &mut Game, p: PlayerId, _m: PermId) -> Res<Ready> {
    go(move |g| {
        // the mill's triggers (Syr Konrad) wait until the return has been chosen
        lh::hold_triggers(g, |g| {
            crate::engine::zones::mill(g, p, 2)?;
            let cands = lh::gy_creatures(g, p);
            if cands.is_empty() {
                return Ok(());
            }
            let labels: Vec<String> = cands.iter().map(|&c| choices::card_label(g, c)).collect();
            let prompt = "Liliana, the Last Hope -2: return which creature card from your graveyard to your hand?";
            if let Some(k) = choices::choose(g, p, "choose", prompt, &labels, Some("return none"), None)? {
                lh::return_card(g, p, cands[k]);
            }
            Ok(())
        })
    })
}

fn lh_minus7(_g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    go(move |g| lh::emblem(g, p, m))
}

fn elspeth_emblem(_g: &mut Game, p: PlayerId, m: PermId) -> Res<Ready> {
    go(move |g| elspeth::emblem(g, p, m))
}
