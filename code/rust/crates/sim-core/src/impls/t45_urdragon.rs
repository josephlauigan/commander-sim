//! Tier 5 pool deck `ur-dragon-five-color-dragons` (EDHREC's bracket-4 average list): the cards the ability language
//! doesn't cover (rust/agents/t45-urdragon.md). "Dragon spells you cast cost {N} less" (Dragonlord's Servant,
//! Dragonspeaker Shaman, Sarkhan) and "Dragons you control have indestructible" (Call the Spirit Dragons) are compiled
//! (dsl_parse.rs, `// --- Tiers 4/5 (urdragon)`); the rest is here, with small hooks in the engine marked the same way.
//!
//! - The Ur-Dragon: eminence, in the command zone or on the battlefield: your other Dragon spells cost {1} less
//!   (mana::cost_of); one or more Dragons you control attack: draw that many, then put a permanent card from your hand
//!   onto the battlefield: the nonland one worth most, or a land when that saves under 3 mana (`ur_pick`); never Tiamat
//!   (its search is "if you cast it").
//! - Ancient Brass Dragon: combat damage to a player: a d20; creature cards from all graveyards with total mana value
//!   up to the roll come back under your control (the most mana value that fits).
//! - Ancient Copper Dragon: combat damage to a player: a d20, that many Treasures.
//! - Ancient Gold Dragon: combat damage to a player: a d20, that many 1/1 blue Faerie Dragon fliers.
//! - Ancient Silver Dragon: combat damage to a player: a d20, draw that many; no maximum hand size for the game.
//! - Call the Spirit Dragons: your upkeep: for each colour a +1/+1 counter on a Dragon of yours of that colour (as many
//!   different Dragons as can be: a matching); five different Dragons: you win.
//! - Dracogenesis: your Dragon spells cost no mana (mana::cost_of; commander tax still paid).
//! - Dragon's Hoard: a Dragon of yours enters: a gold counter; {T}, remove one: draw (at the end-of-turn window).
//! - Haven of the Spirit Dragon: {C}, or any colour for a Dragon creature spell; {2},{T}, sacrifice: the best Dragon
//!   creature card from your graveyard to hand (at the end-of-turn window). Left out: Ugin planeswalker cards.
//! - Hellkite Courser: enters: a commander of yours in the command zone onto the battlefield with haste; it goes back
//!   to the command zone at the next end step (turn::end_step, `courser_return`).
//! - Klauth, Unrivaled Ancient: attacks: X mana of any colour (X: the attackers' total power), only for spells,
//!   kept all turn for AI and person.
//! - Lathliss, Dragon Queen: another nontoken Dragon of yours enters: a 5/5 red Dragon flier; {1}{R}: Dragons +1/+0,
//!   used before an open attack with the spare mana when nothing in hand can be cast.
//! - Miirym, Sentinel Wyrm: another nontoken Dragon of yours enters: a token copy of it that isn't legendary.
//! - Morophon, the Boundless: names a creature type as it enters (the deck's most common); spells of that type cost
//!   {W}{U}{B}{R}{G} less (only coloured mana, mana::cost_of); your other creatures of that type get +1/+1.
//! - Mox Jasper: {T}: one mana of any colour, only while you control a Dragon (Maskwood Nexus and changelings count).
//! - Rith, Liberated Primeval: your other Dragons have ward {2} (removal::aura_ward). Its end-step Dragon comes when an
//!   opponent's creature died during your turn. Left out: "excess damage" (the engine does not track it).
//! - Rivaz of the Claw: {T}: two mana of any colour, only for Dragon creature spells (mana.rs); once during each of
//!   your turns, AI and person may cast a Dragon creature card from your graveyard. Any Dragon creature spell cast
//!   from your graveyard while Rivaz is out gains a dies-exile trigger that persists after Rivaz leaves.
//! - Roaming Throne: names a creature type as it enters and is that type too; another creature of yours of that type:
//!   its triggered abilities that go on the stack trigger an additional time (stack::queue_triggers). Left out: card
//!   code that runs at once rather than as a trigger.
//! - Scion of Draco: costs {2} less per basic land type among your lands; your creatures have vigilance (white),
//!   hexproof (blue), lifelink (black), first strike (red) and trample (green).
//! - Scion of the Ur-Dragon: {2} at an opponent's end of turn with Rivaz out and no Dragon in the graveyard: the best
//!   Dragon creature card from the library into the graveyard (Rivaz casts it next turn), and Scion becomes a copy of it
//!   until end of turn. JD's `scion` seat (Scion is its commander) uses `t6_scion::urdragon_options` instead.
//! - Twinflame Tyrant: damage from your sources to opponents and their permanents is doubled (combat::fiery).
//! - Ureni of the Unwritten: enters or attacks: the top eight; the best Dragon creature card among them onto the
//!   battlefield, the rest to the bottom in a random order.
//! - Urza's Incubator: names a creature type as it enters; creature spells of that type cost {2} less.
//! - Cosmic Cube: whenever you attack, look at the top six cards: cast one free with mana value up to the greatest power
//!   among your attackers (read as the trigger resolves; a cost increase is still paid, `mana::cost_of_free`), the rest on
//!   the bottom in a random order. The AI casts the eligible card with the highest mana value plus a tenth of its plan
//!   priority; a person chooses (`human::urdragon::cube_choose`). Ward {2} is the card data's.

use crate::cards::{CardDb, Colors};
use crate::engine::cast::{additional_cost, cast_card, castable, spell_targets};
use crate::engine::mana::{
    can_pay, can_pay_price, can_pay_spell, cost_of, cost_of_free, pay, pay_price, restr_ok, total_mana,
};
use crate::engine::pool::Kind;
use crate::engine::pool::Restr;
use crate::engine::repl;
use crate::engine::reserve;
use crate::engine::stack::{ability_window, trigger_window};
use crate::engine::tutors::card_worth;
use crate::engine::values::{card_name, colors_of, epow, has_type};
use crate::engine::zones::{Enter, Tokens, Zone, add_treasure, draw, enter, enter_token_copy_with, leave, make_tokens};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::lands::{can_pay_without, pay_without, sac_land};
use crate::impls::partials::eot_kw;
use crate::satsum::SatSum;
use crate::state::{CopyExc, Ctx, DataKey, Game, Val};
use crate::sym::Sym;

pub const UR_DRAGON: &str = "The Ur-Dragon";
pub const BRASS: &str = "Ancient Brass Dragon";
const COPPER: &str = "Ancient Copper Dragon";
const GOLD: &str = "Ancient Gold Dragon";
const SILVER: &str = "Ancient Silver Dragon";
const CALL: &str = "Call the Spirit Dragons";
const DRACOGENESIS: &str = "Dracogenesis";
const HOARD: &str = "Dragon's Hoard";
const HAVEN: &str = "Haven of the Spirit Dragon";
const COURSER: &str = "Hellkite Courser";
const KLAUTH: &str = "Klauth, Unrivaled Ancient";
const LATHLISS: &str = "Lathliss, Dragon Queen";
const MIIRYM: &str = "Miirym, Sentinel Wyrm";
const MOROPHON: &str = "Morophon, the Boundless";
const JASPER: &str = "Mox Jasper";
const RITH: &str = "Rith, Liberated Primeval";
const RIVAZ: &str = "Rivaz of the Claw";
const THRONE: &str = "Roaming Throne";
const DRACO: &str = "Scion of Draco";
const SCION: &str = "Scion of the Ur-Dragon";
pub(crate) const TIAMAT: &str = "Tiamat";
pub const TYRANT: &str = "Twinflame Tyrant";
const URENI: &str = "Ureni of the Unwritten";
const INCUBATOR: &str = "Urza's Incubator";
const CUBE: &str = "Cosmic Cube";

// ------------------------------------------------------------------ helpers
fn owner(g: &Game, src: PermId) -> PlayerId {
    g.perm(src).owner
}

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn pname(g: &Game, p: PlayerId) -> Sym {
    g.player(p).name
}

fn cname(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

/// p's live permanents named `name`
fn named(g: &Game, p: PlayerId, name: &str) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| live(g, m) && card_name(g, m) == Some(name)).collect()
}

/// is card c a Dragon (a changeling is every creature type)
pub fn dragon_card(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    d.has_subtype("dragon") || d.has_kw("changeling")
}

pub(crate) fn dragon_creature_card(g: &Game, c: CardId) -> bool {
    g.db.get(c).creature && dragon_card(g, c)
}

/// is permanent m a Dragon creature
fn is_dragon(g: &Game, m: PermId) -> bool {
    live(g, m) && g.is_creature(m) && has_type(g, m, "dragon")
}

fn dragons_of(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| is_dragon(g, m)).collect()
}

/// a creature card's worth for putting onto the battlefield: its deck priority, else its size
fn body_worth(g: &Game, p: PlayerId, c: CardId) -> f64 {
    let d = g.db.get(c);
    card_worth(g, p, c, false).max(0.0) / 10.0 + d.cmc as f64 + d.bomb as f64 + d.pow as f64 / 2.0
}

fn d20(g: &mut Game) -> u32 {
    g.rng.below(20) as u32 + 1
}

fn mark(g: &Game, m: PermId, what: &str) -> bool {
    matches!(g.perm(m).data.get(DataKey::T45Dragon), Some(Val::Str(s)) if *s == what)
}

/// the creature type a permanent named as it entered
fn chosen(g: &Game, m: PermId) -> Option<Sym> {
    crate::impls::galadriel::ctype(g, m)
}

/// as it enters, name a creature type (the AI's: the type most of its creature cards share)
fn name_type(g: &mut Game, p: PlayerId, m: PermId) -> Res<Sym> {
    let what = g.perm(m).name;
    let t = crate::impls::galadriel::choose_type(g, p, &what)?;
    g.perm_mut(m).data.set(DataKey::Ctype, Val::Str(t));
    crate::glog!(g, "    {} names {}", what, t);
    Ok(t)
}

fn of_type(g: &Game, c: CardId, t: Sym) -> bool {
    let d = g.db.get(c);
    d.has_subtype(t) || d.has_kw("changeling")
}

// ================================================================== cost changes (mana::cost_of)
/// The Ur-Dragon's eminence: in the command zone or on the battlefield, your other Dragon spells cost {1} less (once
/// for the commander, once more for each other copy on the battlefield)
pub fn eminence(g: &Game, p: PlayerId, c: CardId) -> i32 {
    if !dragon_card(g, c) || cname(g, c) == UR_DRAGON {
        return 0;
    }
    let pl = g.player(p);
    let zone = pl.commanders().any(|x| pl.cmd_zone_of(x) && cname(g, x) == UR_DRAGON) as i32;
    -(zone + named(g, p, UR_DRAGON).into_iter().filter(|&m| !g.perm(m).neutered).count() as i32)
}

/// Dracogenesis: you may cast Dragon spells without paying their mana costs
pub fn free_dragon(g: &Game, p: PlayerId, c: CardId) -> bool {
    dragon_card(g, c) && named(g, p, DRACOGENESIS).iter().any(|&m| !g.perm(m).neutered)
}

/// Morophon: spells of the chosen type cost {W}{U}{B}{R}{G} less (only coloured mana), once per Morophon
/// (the colours it did not use come back: they take a coloured symbol off a cost added later)
pub fn morophon_pips(g: &Game, p: PlayerId, c: CardId, pips: &mut String) -> String {
    let mut unused = String::new();
    for m in named(g, p, MOROPHON).into_iter().filter(|&m| !g.perm(m).neutered) {
        if chosen(g, m).is_some_and(|t| of_type(g, c, t)) {
            for col in ['W', 'U', 'B', 'R', 'G'] {
                match pips.find(col) {
                    Some(i) => {
                        pips.remove(i);
                    }
                    None => unused.push(col),
                }
            }
        }
    }
    unused
}

/// Urza's Incubator: creature spells of the chosen type cost {2} less
fn incubator_cost(g: &Game, src: Src, caster: PlayerId, c: CardId) -> i32 {
    let Some(t) = chosen(g, src) else { return 0 };
    if owner(g, src) == caster && live(g, src) && g.db.get(c).creature && of_type(g, c, t) { -2 } else { 0 }
}

fn incubator_as(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    name_type(g, p, m).map(|_| ())
}

// ================================================================== Morophon, the Boundless
fn morophon_as(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    name_type(g, p, m)?;
    g.selfpt = true; // the +1/+1 is read through `creature_pt`
    Ok(())
}

/// Other creatures you control of the chosen type get +1/+1 (once per Morophon)
fn morophon_pt(g: &Game, m: PermId) -> (i32, i32) {
    let p = g.perm(m).owner;
    let n = named(g, p, MOROPHON)
        .into_iter()
        .filter(|&x| x != m && chosen(g, x).is_some_and(|t| has_type(g, m, t)))
        .count() as i32;
    (n, n)
}

// ================================================================== Roaming Throne
fn throne_as(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    let t = name_type(g, p, m)?;
    let x = g.perm_mut(m);
    if !x.ttypes.contains(&t) {
        x.ttypes.push(t); // it is the chosen type in addition to its other types
    }
    Ok(())
}

/// a triggered ability of another creature you control of the chosen type triggers an additional time, once per
/// Roaming Throne (stack::queue_triggers)
pub fn throne_extra(g: &Game, src: PermId) -> usize {
    let x = g.perm(src);
    if !x.on_bf || x.phased || !g.is_creature(src) {
        return 0;
    }
    named(g, x.owner, THRONE)
        .into_iter()
        .filter(|&t| t != src && !g.perm(t).neutered && chosen(g, t).is_some_and(|k| has_type(g, src, k)))
        .count()
}

// ================================================================== The Ur-Dragon
/// which declared attackers The Ur-Dragon's trigger counts: the Dragon creatures the attacking player controls, decided as
/// the trigger goes on the stack (`CardImpl::attack_counts`), so the count holds at the probe and at resolution
fn ur_counts(g: &Game, _src: Src, p: PlayerId, m: PermId) -> bool {
    g.perm(m).owner == p && g.is_creature(m) && has_type(g, m, "dragon")
}

/// Whenever one or more Dragons you control attack, draw that many cards, then you may put a permanent card from your
/// hand onto the battlefield (the best nonland one). The guard uses the controller the trigger stored
/// (`trigger_controller`), not whether The Ur-Dragon is still out: the ability is on the stack independent of its source
/// and resolves if the Dragon is destroyed or bounced in response (CR 113.7a)
fn ur_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    let n = atk.len() as u32; // `atk` holds the Dragons counted as the trigger went on the stack (`ur_counts`)
    if p != crate::engine::hooks::trigger_controller(g, src) || n == 0 {
        return Ok(vec![]);
    }
    if !trigger_window(g, p, Some(src), &format!("draw {n}, then put a permanent onto the battlefield"), Some(6.0))? {
        return Ok(vec![]);
    }
    draw(g, p, n, false)?;
    // a permanent card: a land too (an Aura has nothing to enchant as it enters, so the AI leaves it)
    let cs: Vec<CardId> = g
        .player(p)
        .hand
        .iter()
        .copied()
        .filter(|&c| g.db.get(c).land || (g.db.get(c).perm && !g.db.get(c).has_subtype("aura")))
        .collect();
    let pick = if crate::human::is_human(g, p) && !crate::human::urdragon::repeat_on(g, p) {
        // a person chooses which permanent card (or none: "you may")
        if cs.is_empty() {
            return Ok(vec![]);
        }
        let labels: Vec<String> = cs.iter().map(|&c| crate::human::choices::card_label(g, c)).collect();
        let prompt = "The Ur-Dragon: put a permanent card from your hand onto the battlefield?";
        crate::human::choices::choose(g, p, "choose", prompt, &labels, Some("none"), None)?.map(|k| cs[k])
    } else {
        ur_pick(g, p, &cs)
    };
    let Some(c) = pick else { return Ok(vec![]) };
    let pl = g.player_mut(p);
    if let Some(i) = pl.hand.iter().position(|&x| x == c) {
        pl.hand.remove(i);
        crate::glog!(g, "    {} puts {} onto the battlefield (The Ur-Dragon)", pname(g, p), cname(g, c));
        if g.db.get(c).land {
            // a land put onto the battlefield is not a land drop: its enters effect, landfall, a fetch land
            crate::impls::t12_windgrace::land_onto_bf(g, p, c, false)?;
        } else {
            enter(g, p, c, Enter::default())?;
        }
    }
    Ok(vec![])
}

/// what putting nonland permanent card c onto the battlefield saves or adds, against a land's 3 (1.5 from six lands):
/// its mana value (the mana not spent), a bomb's rating, a creature's size, a mana rock's mana
pub(crate) fn free_worth(g: &Game, c: CardId) -> f64 {
    let d = g.db.get(c);
    let rock = d.tags.str(crate::tag::Tag::Rock).and_then(|r| r.split(':').next()?.parse::<f64>().ok()).unwrap_or(0.0);
    d.cmc as f64 + d.bomb as f64 + d.pow as f64 / 2.0 + rock
}

/// the AI's permanent card from its hand: the nonland one worth most (`body_worth`), unless it saves little
/// (`free_worth` under a land's worth) and there is a land card to ramp with. Never Tiamat in the urdragon seat: its
/// search is "if you cast it", so put onto the battlefield it would do nothing (it stays in hand to be cast).
pub fn ur_pick(g: &Game, p: PlayerId, cs: &[CardId]) -> Option<CardId> {
    let (lands, mut rest): (Vec<CardId>, Vec<CardId>) = cs.iter().partition(|&&c| g.db.get(c).land);
    if crate::impls::t45_urdragon_combos::scion_seat(g, p) {
        rest.retain(|&c| &*g.db.get(c).name != TIAMAT);
        // Spark Double put onto the battlefield now would copy something else (see `spark_hold`)
        if rest.iter().any(|&c| &*g.db.get(c).name == "Spark Double")
            && crate::impls::t45_urdragon_combos::spark_hold(g, p)
        {
            rest.retain(|&c| &*g.db.get(c).name != "Spark Double");
        }
    }
    rest.retain(|&c| !crate::impls::draconic_visitor::held(g, p, c));
    let best = crate::engine::zones::max_by(&rest, |c| body_worth(g, p, c));
    let land = crate::impls::t12_windgrace::pick_lands(g, p, &lands, 1, false).into_iter().next();
    let land_worth = if g.player(p).lands.len() >= 6 { 1.5 } else { 3.0 };
    match (best, land) {
        (Some(b), Some(l)) => Some(if free_worth(g, b) < land_worth { l } else { b }),
        (b, l) => b.or(l),
    }
}

// ================================================================== the Ancient Dragons
fn connects(g: &Game, src: Src, p: PlayerId, a: PermId) -> bool {
    a == src && p == owner(g, src)
}

/// Ancient Copper Dragon: roll a d20, that many Treasures
fn copper_damage(g: &mut Game, src: Src, p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if !connects(g, src, p, a) || !trigger_window(g, p, Some(src), "roll a d20: Treasures", Some(6.0))? {
        return Ok(());
    }
    let n = d20(g);
    crate::glog!(g, "    {} rolls {}: {} Treasures", cname(g, g.perm(src).cd.unwrap()), n, n);
    add_treasure(g, p, n as i32)
}

/// Ancient Gold Dragon: roll a d20, that many 1/1 blue Faerie Dragon creature tokens with flying
fn gold_damage(g: &mut Game, src: Src, p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if !connects(g, src, p, a) || !trigger_window(g, p, Some(src), "roll a d20: Faerie Dragons", Some(6.0))? {
        return Ok(());
    }
    let n = d20(g);
    crate::glog!(g, "    Ancient Gold Dragon rolls {n}: {n} Faerie Dragons");
    let spec = Tokens {
        fly: true,
        color: Some(Colors::from_letters("U")),
        types: vec!["faerie", "dragon"],
        ..Tokens::new(n, 1)
    };
    make_tokens(g, p, spec).map(|_| ())
}

/// Ancient Silver Dragon: roll a d20, draw that many; no maximum hand size for the rest of the game
fn silver_damage(g: &mut Game, src: Src, p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if !connects(g, src, p, a) || !trigger_window(g, p, Some(src), "roll a d20: draw", Some(6.0))? {
        return Ok(());
    }
    let n = d20(g);
    crate::glog!(g, "    Ancient Silver Dragon rolls {n}: draw {n}");
    g.player_mut(p).t0s.nomax = true;
    draw(g, p, n, false)
}

/// creature cards in the graveyards (card, its owner) that may enter the battlefield
pub fn gy_creatures(g: &Game) -> Vec<(CardId, PlayerId)> {
    if crate::impls::t45_winota::jailed(g) {
        return vec![]; // Soulless Jailer
    }
    g.players
        .iter()
        .filter(|q| q.alive)
        .flat_map(|q| q.gy.iter().filter(|&&c| g.db.get(c).creature).map(move |&c| (c, q.id)))
        .collect()
}

/// the creature cards with the most worth whose total mana value is at most x (a knapsack over mana value)
pub fn brass_pick(g: &Game, p: PlayerId, x: u32) -> Vec<(CardId, PlayerId)> {
    let cands = gy_creatures(g);
    let x = x as usize;
    // best[w]: (worth, picks) with total mana value w or less
    let mut best: Vec<(f64, Vec<usize>)> = vec![(0.0, vec![]); x + 1];
    for (i, &(c, _)) in cands.iter().enumerate() {
        let mv = g.db.get(c).cmc as usize;
        let v = body_worth(g, p, c);
        for w in (mv..=x).rev() {
            let cand = best[w - mv].0 + v;
            if cand > best[w].0 {
                let mut picks = best[w - mv].1.clone();
                picks.push(i);
                best[w] = (cand, picks);
            }
        }
    }
    best[x].1.iter().map(|&i| cands[i]).collect()
}

fn brass_choose(g: &Game, p: PlayerId, roll: u32) -> Res<Vec<(CardId, PlayerId)>> {
    let mut left = gy_creatures(g);
    let mut remaining = roll;
    let mut picks = vec![];
    loop {
        left.retain(|&(c, _)| g.db.get(c).cmc <= remaining);
        if left.is_empty() {
            break;
        }
        let labels: Vec<String> = left
            .iter()
            .map(|&(c, q)| format!("{} ({}'s graveyard, mana value {})", cname(g, c), pname(g, q), g.db.get(c).cmc))
            .collect();
        let Some(i) = crate::human::choices::choose(
            g,
            p,
            "choose",
            &format!("Ancient Brass Dragon: rolled {roll}; return which creature? ({remaining} mana value left)"),
            &labels,
            Some("done"),
            None,
        )?
        else {
            break;
        };
        let pick = left.remove(i);
        remaining -= g.db.get(pick.0).cmc;
        picks.push(pick);
    }
    Ok(picks)
}

/// Ancient Brass Dragon: roll a d20; creature cards with total mana value X or less from graveyards onto the
/// battlefield under your control
fn brass_damage(g: &mut Game, src: Src, p: PlayerId, a: PermId, _d: PlayerId, _dmg: i32) -> Res {
    if !connects(g, src, p, a) {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "roll a d20: reanimate", Some(6.0))? {
        return Ok(());
    }
    let x = d20(g);
    crate::glog!(g, "    Ancient Brass Dragon rolls {x}");
    let person = crate::human::is_human(g, p);
    let mut picks = if person { brass_choose(g, p, x)? } else { brass_pick(g, p, x) };
    let worth: f64 = picks.iter().map(|&(c, _)| body_worth(g, p, c)).sum();
    let mut owners: Vec<PlayerId> = picks.iter().map(|x| x.1).collect();
    owners.sort();
    owners.dedup();
    let mut hated = false;
    for q in owners {
        hated |= crate::impls::common::gy_response(g, p, worth, q)?; // Tormod's Crypt and the like
    }
    if hated && !person {
        picks = brass_pick(g, p, x);
    }
    for (c, q) in picks {
        let gy = &mut g.player_mut(q).gy;
        let Some(i) = gy.iter().position(|&y| y == c) else { continue };
        gy.remove(i);
        crate::glog!(g, "    {} returns {} to the battlefield", pname(g, p), cname(g, c));
        enter(g, p, c, Enter { orig: (q != p).then_some(q), ..Enter::default() })?;
    }
    Ok(())
}

// ================================================================== Call the Spirit Dragons
/// for each colour (W U B R G), the Dragon that gets its counter: as many different Dragons as can be (a bipartite
/// matching), a colour whose Dragons all went to other colours puts its counter on one of them again
pub fn call_assign(g: &Game, p: PlayerId) -> Vec<(char, PermId)> {
    let dragons = dragons_of(g, p);
    let cols = ['W', 'U', 'B', 'R', 'G'];
    let cand: Vec<Vec<usize>> =
        cols.iter().map(|&ch| (0..dragons.len()).filter(|&i| colors_of(g, dragons[i]).has(ch)).collect()).collect();
    // Kuhn's augmenting paths: owner_of[dragon] = colour
    let mut owner_of: Vec<Option<usize>> = vec![None; dragons.len()];
    fn augment(k: usize, cand: &[Vec<usize>], seen: &mut [bool], owner_of: &mut [Option<usize>]) -> bool {
        for &i in &cand[k] {
            if seen[i] {
                continue;
            }
            seen[i] = true;
            if owner_of[i].is_none_or(|o| augment(o, cand, seen, owner_of)) {
                owner_of[i] = Some(k);
                return true;
            }
        }
        false
    }
    for k in 0..cols.len() {
        let mut seen = vec![false; dragons.len()];
        augment(k, &cand, &mut seen, &mut owner_of);
    }
    let mut out = vec![];
    for (k, &ch) in cols.iter().enumerate() {
        if let Some(i) = owner_of.iter().position(|&o| o == Some(k)) {
            out.push((ch, dragons[i]));
        } else if let Some(&i) = cand[k].first() {
            out.push((ch, dragons[i]));
        }
    }
    out
}

fn call_upkeep(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if p != owner(g, src) || !live(g, src) || dragons_of(g, p).is_empty() {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "a +1/+1 counter for each colour", Some(5.0))? {
        return Ok(());
    }
    let picks = call_assign(g, p);
    let mut got: Vec<PermId> = vec![];
    for &(_, m) in &picks {
        if live(g, m) {
            repl::put_plus(g, m, 1);
            if !got.contains(&m) {
                got.push(m);
            }
        }
    }
    if got.len() >= 5 {
        crate::glog!(g, "    {} put counters on five Dragons", pname(g, p));
        return crate::ai::win(g, p, "Call the Spirit Dragons", Some(false));
    }
    Ok(())
}

// ================================================================== Dragon's Hoard
pub fn gold(g: &Game, m: PermId) -> i64 {
    match g.perm(m).data.get(DataKey::T45Dragon) {
        Some(Val::Int(n)) => *n,
        _ => 0,
    }
}

/// Whenever a Dragon you control enters, put a gold counter on Dragon's Hoard
fn hoard_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if p != owner(g, src) || !live(g, src) || !is_dragon(g, m) {
        return Ok(());
    }
    if trigger_window(g, p, Some(src), "a gold counter", Some(1.0))? && live(g, src) {
        let n = gold(g, src) + 1;
        g.perm_mut(src).data.set(DataKey::T45Dragon, Val::Int(n));
    }
    Ok(())
}

/// {T}, remove a gold counter: draw a card (at the end-of-turn window, when the mana is no longer needed)
fn hoard_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some() || p != owner(g, src) || !live(g, src) || g.perm(src).tapped || gold(g, src) <= 0 {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 2.0,
        label: "Dragon's Hoard: draw".into(),
        act: Some(Action::Ability { src, f: hoard_go, arg: 0 }),
    }])
}

pub fn hoard_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src) || g.perm(src).tapped || gold(g, src) <= 0 {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    let n = gold(g, src) - 1;
    g.perm_mut(src).data.set(DataKey::T45Dragon, Val::Int(n));
    crate::engine::stack::ability_run(g, p, Some(src), None, "draw a card", None, None, |g| draw(g, p, 1, false))?;
    Ok(true)
}

// ================================================================== Haven of the Spirit Dragon
/// {C}, or one mana of any colour for a Dragon creature spell
fn haven_colors(g: &Game, p: PlayerId, _l: PermId) -> Colors {
    if restr_ok(g, p, Restr::DragonCreature) { Colors::ALL } else { Colors::NONE }
}

// ================================================================== Maelstrom of the Spirit Dragon
const MAELSTROM: &str = "Maelstrom of the Spirit Dragon";

/// {C}, or one mana of any colour for a Dragon spell (or an Omen spell: none is modeled)
fn maelstrom_colors(g: &Game, p: PlayerId, _l: PermId) -> Colors {
    if restr_ok(g, p, Restr::Subtype("dragon")) { Colors::ALL } else { Colors::NONE }
}

/// the Dragon card in p's library an AI would fetch: the biggest body (`body_worth`) among those of mana value 4 to
/// `cap` (worth a land, and castable soon)
fn best_lib_dragon(g: &Game, p: PlayerId, cap: usize) -> Option<CardId> {
    let cs: Vec<CardId> = crate::engine::zones::searchable(g, p)
        .into_iter()
        .filter(|&c| dragon_card(g, c) && (4..=cap).contains(&(g.db.get(c).cmc as usize)))
        .collect();
    crate::engine::zones::max_by(&cs, |c| body_worth(g, p, c))
}

/// {4}, {T}, sacrifice Maelstrom of the Spirit Dragon: search for a Dragon card, reveal it, put it into your hand. The
/// AI cracks it with a land to spare (six lands, so five stay) for a Dragon it can cast soon (mana value 4 or more, at
/// most one above its lands once Maelstrom is gone: a land drop). At the end of the turn before its own (the mana
/// would untap anyway) it is a 1.4 play; in its second main phase, with seven lands, a 0.7 one.
fn maelstrom_options(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let n = g.player(p).lands.len();
    if post == Some(false) || n < 6 || (post.is_some() && n < 7) || g.perm(l).tapped || !can_pay_without(g, p, l, 4, "")
    {
        return Ok(vec![]);
    }
    if best_lib_dragon(g, p, n).is_none() {
        return Ok(vec![]); // no Dragon worth a land that it can cast soon
    }
    Ok(vec![Opt {
        utility: if post.is_none() { 1.4 } else { 0.7 },
        label: "Maelstrom of the Spirit Dragon: search for a Dragon".into(),
        act: Some(Action::Plan { f: maelstrom_go, arg: l.0 as i64 }),
    }])
}

fn maelstrom_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    if !g.player(p).lands.contains(&l) || g.perm(l).tapped || !pay_without(g, p, l, 4, "")? {
        return Ok(false);
    }
    let Some(want) = best_lib_dragon(g, p, g.player(p).lands.len()) else { return Ok(false) };
    let cd = g.perm(l).card();
    g.perm_mut(l).tapped = true;
    sac_land(g, p, l)?; // the sacrifice is a cost: it leaves before the ability can be answered
    crate::engine::stack::ability_run(g, p, None, Some(cd), "search for a Dragon card", None, None, |g| {
        // (the card is chosen now; if it has left the library, the best Dragon still there is taken)
        let pick = if g.player(p).library.contains(&want) { want } else { best_lib_dragon(g, p, 99).unwrap_or(want) };
        crate::impls::t1::tutor_named(g, p, &|_, c| c == pick, 1, "hand", MAELSTROM).map(|_| ())
    })?;
    Ok(true)
}

fn best_gy_dragon(g: &Game, p: PlayerId) -> Option<CardId> {
    let cs: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| dragon_creature_card(g, c)).collect();
    crate::engine::zones::max_by(&cs, |c| body_worth(g, p, c))
}

/// {2},{T}, sacrifice: the best Dragon creature card from your graveyard to your hand (at the end-of-turn window)
fn haven_options(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_some() || g.perm(l).tapped || !can_pay_without(g, p, l, 2, "") {
        return Ok(vec![]);
    }
    let Some(c) = best_gy_dragon(g, p) else { return Ok(vec![]) };
    if g.db.get(c).cmc < 5 {
        return Ok(vec![]); // worth a land only for a big Dragon
    }
    Ok(vec![Opt {
        utility: 1.4,
        label: "Haven of the Spirit Dragon".into(),
        act: Some(Action::Plan { f: haven_go, arg: ((c.0 as i64) << 32) | l.0 as i64 }),
    }])
}

fn haven_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (l, c) = (PermId((arg & 0xffff_ffff) as u32), CardId((arg >> 32) as u16));
    if !g.player(p).lands.contains(&l) || g.perm(l).tapped || !g.player(p).gy.contains(&c) {
        return Ok(false);
    }
    if !pay_without(g, p, l, 2, "")? {
        return Ok(false);
    }
    let haven = g.perm(l).card();
    sac_land(g, p, l)?;
    let what = format!("{} to hand", cname(g, c));
    if crate::engine::stack::ability_window_card(g, p, haven, &what, None, None)? {
        let gy = &mut g.player_mut(p).gy;
        if let Some(i) = gy.iter().position(|&x| x == c) {
            gy.remove(i);
            g.player_mut(p).hand.push(c);
            crate::glog!(g, "  {} returns {} with Haven of the Spirit Dragon", pname(g, p), cname(g, c));
        }
    }
    Ok(true)
}

// ================================================================== Hellkite Courser
/// When it enters, you may put a commander you own from the command zone onto the battlefield. It gains haste. Return
/// it to the command zone at the beginning of the next end step.
fn courser_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m != src || p != owner(g, src) {
        return Ok(());
    }
    let Some(mut c) = g.player(p).cmds_in_zone().max_by_key(|&c| g.db.get(c).cmc) else { return Ok(()) };
    if !trigger_window(g, p, Some(src), "your commander onto the battlefield", Some(6.0))?
        || !g.player(p).cmd_zone_of(c)
    {
        return Ok(());
    }
    if crate::human::is_human(g, p) {
        // "you may": a person is asked, and which commander when two or more wait in the command zone
        let cmds: Vec<CardId> = g.player(p).cmds_in_zone().collect();
        let pick = if let [only] = cmds[..] {
            let prompt = format!("Hellkite Courser: put {} onto the battlefield?", cname(g, only));
            crate::human::choices::yes_no(g, p, &prompt)?.then_some(only)
        } else {
            let labels: Vec<String> = cmds.iter().map(|&x| crate::human::choices::card_label(g, x)).collect();
            let prompt = "Hellkite Courser: put which commander onto the battlefield?";
            crate::human::choices::choose(g, p, "choose", prompt, &labels, Some("none"), None)?.map(|k| cmds[k])
        };
        match pick {
            Some(x) => c = x,
            None => return Ok(()),
        }
    }
    g.player_mut(p).set_cmd_zone(c, false);
    let n = enter(g, p, c, Enter::default())?;
    g.perm_mut(n).is_cmd = true;
    eot_kw(g, n, "haste");
    g.perm_mut(n).data.set(DataKey::T45Dragon, Val::Str("courser"));
    crate::glog!(g, "    {} puts {} onto the battlefield (Hellkite Courser)", pname(g, p), cname(g, c));
    Ok(())
}

/// at the beginning of the end step: the commanders Hellkite Courser put onto the battlefield go back to the command
/// zone (turn.rs, each end step)
pub fn courser_return(g: &mut Game) -> Res {
    let back: Vec<PermId> = g
        .players
        .iter()
        .flat_map(|q| q.perms.iter().copied())
        .filter(|&m| live(g, m) && mark(g, m, "courser"))
        .collect();
    for m in back {
        g.perm_mut(m).data.remove(DataKey::T45Dragon);
        crate::glog!(g, "    {} returns to the command zone (Hellkite Courser)", g.perm(m).name);
        leave(g, m)?;
        crate::engine::zones::to_zone_card(g, m, Zone::Lib); // a commander goes to the command zone instead
    }
    Ok(())
}

// ================================================================== Klauth, Unrivaled Ancient
/// Whenever Klauth attacks, add X mana in any combination of colours, where X is the total power of attacking creatures
/// (kept until end of turn)
fn klauth_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if p != owner(g, src) || !atk.contains(&src) {
        return Ok(vec![]);
    }
    if !trigger_window(g, p, Some(src), "mana equal to the attackers' power", Some(3.0))? {
        return Ok(vec![]);
    }
    let x: i32 = atk.iter().filter(|&&m| live(g, m) && owner(g, m) == p).map(|&m| epow(g, m)).ssum();
    g.player_mut(p).mana.add_kept_restr(Kind::Any, Restr::SpellOnly, x.max(0) as u32); // kept until the end of the turn
    crate::glog!(g, "    Klauth adds {} mana", x.max(0));
    Ok(vec![])
}

// ================================================================== Lathliss, Miirym
/// another nontoken Dragon of src's controller entered
fn other_nontoken_dragon(g: &Game, src: Src, p: PlayerId, m: PermId) -> bool {
    m != src && p == owner(g, src) && live(g, src) && !g.perm(m).token && is_dragon(g, m)
}

/// Lathliss: whenever another nontoken Dragon you control enters, create a 5/5 red Dragon creature token with flying
fn lathliss_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if !other_nontoken_dragon(g, src, p, m) || !trigger_window(g, p, Some(src), "a 5/5 Dragon", Some(4.0))? {
        return Ok(());
    }
    let spec = Tokens { fly: true, color: Some(Colors::from_letters("R")), types: vec!["dragon"], ..Tokens::new(1, 5) };
    make_tokens(g, p, spec).map(|_| ())
}

/// Lathliss: {1}{R}: Dragons you control get +1/+0 until end of turn. Before an open attack (as Scourge of Valkas's
/// firebreathing), with nothing in hand to cast: as many times as the mana allows, keeping two
fn lathliss_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if p != owner(g, src) || post != Some(false) || !live(g, src) || g.active != Some(p) {
        return Ok(vec![]);
    }
    let ds: Vec<PermId> = dragons_of(g, p)
        .into_iter()
        .filter(|&m| !g.perm(m).tapped && (!g.perm(m).sick || crate::engine::combat::has_haste(g, m)))
        .collect();
    // each activation costs {1}{R}: k is what the red sources and the mana can pay, keeping two (model-gaps-b3: it was
    // the mana alone, so an offer could need more red than there was)
    let mut k = (total_mana(g, p, false) as i32 - 2) / 2;
    // (paying k times is monotone: binary search the most that can be paid)
    let (mut lo, mut hi) = (0, k.max(0));
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        if can_pay(g, p, mid as u32, &"R".repeat(mid as usize), false) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    k = lo;
    if ds.is_empty() || k < 1 {
        return Ok(vec![]);
    }
    let castable = g.player(p).hand.iter().any(|&c| {
        let (gn, pips) = cost_of(g, p, c).parts();
        !g.db.get(c).land && can_pay_price(g, p, c, gn, &pips, false)
    });
    let power: i32 = ds.iter().map(|&m| epow(g, m)).ssum();
    if castable || !crate::impls::lands::open_attack(g, p, power + k * ds.len() as i32, true) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 0.3 * (k as usize * ds.len()) as f64,
        label: format!("Lathliss: Dragons +{k}/+0"),
        act: Some(Action::Ability { src, f: lathliss_go, arg: k as i64 }),
    }])
}

/// one activation's effect: Dragons you control get +1/+0 until end of turn (a person's too: `human::urdragon`)
pub fn lathliss_pump(g: &mut Game, p: PlayerId) {
    for m in dragons_of(g, p) {
        crate::impls::common::eot(g, m, 1, 0);
    }
}

fn lathliss_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let k = arg as u32;
    let pips = "R".repeat(k as usize);
    if !live(g, src) || !can_pay(g, p, k, &pips, false) {
        return Ok(false);
    }
    if !pay(g, p, k, &pips, false)?.ok() {
        return Ok(false);
    }
    crate::engine::stack::ability_run(g, p, Some(src), None, &format!("Dragons get +{k}/+0"), None, None, |g| {
        for m in dragons_of(g, p) {
            crate::impls::common::eot(g, m, k as i32, 0);
        }
        Ok(())
    })?;
    Ok(true)
}

/// Miirym: whenever another nontoken Dragon you control enters, create a token that's a copy of it, except the token
/// isn't legendary
fn miirym_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if !other_nontoken_dragon(g, src, p, m) {
        return Ok(());
    }
    let Some(c) = g.perm(m).cd else { return Ok(()) };
    if !trigger_window(g, p, Some(src), &format!("a token copy of {}", cname(g, c)), Some(5.0))? {
        return Ok(());
    }
    enter_token_copy_with(g, p, c, Some(CopyExc { not_legendary: true, ..CopyExc::default() })).map(|_| ())
}

// ================================================================== Rith, Liberated Primeval
/// Other Dragons you control have ward {2} (removal::aura_ward)
pub fn rith_ward(g: &Game, m: PermId) -> u32 {
    if !g.is_creature(m) || !has_type(g, m, "dragon") {
        return 0;
    }
    2 * named(g, g.perm(m).owner, RITH)
        .into_iter()
        .filter(|&r| r != m && crate::engine::chars::grants_after_loss(g, r, m))
        .count() as u32
}

/// your end step, if an opponent's creature died this turn (the engine's stand-in for "was dealt excess damage"):
/// a 4/4 red Dragon with flying
fn rith_end(g: &mut Game, src: Src, p: PlayerId) -> Res {
    let st = g.turn_stamp();
    if p != owner(g, src) || g.active != Some(p) || !g.opps(p).any(|q| g.player(q).creature_died == Some(st)) {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "a 4/4 Dragon", Some(3.0))? {
        return Ok(());
    }
    let spec = Tokens { fly: true, color: Some(Colors::from_letters("R")), types: vec!["dragon"], ..Tokens::new(1, 4) };
    make_tokens(g, p, spec).map(|_| ())
}

// ================================================================== Rivaz of the Claw
// its mana is for Dragon creature spells only: `CardDef::mana_restr` (engine::mana::restr_of)

/// Each live Rivaz supplies an independent permission during its controller's turn.
pub fn rivaz_permissions(g: &Game, p: PlayerId, c: CardId) -> Vec<PermId> {
    if g.active != Some(p) || !dragon_creature_card(g, c) {
        return vec![];
    }
    named(g, p, RIVAZ)
        .into_iter()
        .filter(|&m| !g.perm(m).neutered && g.perm(m).data.get(DataKey::T45Dragon) != Some(&Val::Stamp(g.turn_stamp())))
        .collect()
}

pub fn rivaz_permission(g: &Game, p: PlayerId, c: CardId) -> Option<PermId> {
    rivaz_permissions(g, p, c).into_iter().next()
}

pub fn rivaz_used(g: &Game, p: PlayerId, c: CardId) -> bool {
    g.active == Some(p)
        && dragon_creature_card(g, c)
        && named(g, p, RIVAZ).iter().any(|&m| !g.perm(m).neutered)
        && rivaz_permission(g, p, c).is_none()
}

/// The grant is a cast trigger, independent of the permission that allowed the cast.
pub fn rivaz_cast(g: &mut Game, p: PlayerId, c: CardId, zone: Sym) -> Res<u32> {
    if !matches!(zone, "gy" | "mgy" | "escape") || !dragon_creature_card(g, c) {
        return Ok(0);
    }
    let sources: Vec<_> = named(g, p, RIVAZ).into_iter().filter(|&m| !g.perm(m).neutered).collect();
    let mut grants = 0;
    for src in sources {
        for _ in 0..1 + repl::trigger_copies(g, p, "cast", Some(src)) {
            if trigger_window(g, p, Some(src), "grant the Dragon spell a dies-exile ability", Some(1.0))? {
                grants += 1;
            }
        }
    }
    Ok(grants)
}

/// Once during each of your turns, cast a Dragon creature spell from your graveyard (the best one you can pay for)
fn rivaz_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let st = g.turn_stamp();
    if post.is_none() || p != owner(g, src) || (!live(g, src) || g.perm(src).neutered) || g.active != Some(p) {
        return Ok(vec![]);
    }
    if g.perm(src).data.get(DataKey::T45Dragon) == Some(&Val::Stamp(st)) {
        return Ok(vec![]);
    }
    let cs: Vec<CardId> = g.player(p).gy.clone().into_iter().filter(|&c| dragon_creature_card(g, c)).collect();
    let mut ok = vec![];
    for c in cs {
        if crate::impls::t6_scion::copy_clash(g, p, c) {
            continue; // Scion is a copy of this legendary card this turn: the legend rule would take one
        }
        let (gn, pips) = cost_of(g, p, c).parts();
        g.pay_for = Some(c);
        let can = can_pay_price(g, p, c, gn, &pips, false);
        g.pay_for = None;
        if can && crate::engine::cast::castable(g, p, c, "mgy") {
            ok.push(c);
        }
    }
    let Some(c) = crate::engine::zones::max_by(&ok, |c| body_worth(g, p, c)) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: 2.0 + body_worth(g, p, c) / 10.0,
        label: format!("Rivaz: cast {} from the graveyard", cname(g, c)),
        act: Some(Action::Ability { src, f: rivaz_go, arg: c.0 as i64 }),
    }])
}

fn rivaz_go(g: &mut Game, src: PermId, p: PlayerId, arg: i64) -> Res<bool> {
    let c = CardId(arg as u16);
    let st = g.turn_stamp();
    if (!live(g, src) || g.perm(src).neutered)
        || owner(g, src) != p
        || g.active != Some(p)
        || !dragon_creature_card(g, c)
        || !crate::engine::cast::castable(g, p, c, "mgy")
        || !g.player(p).gy.contains(&c)
        || g.perm(src).data.get(DataKey::T45Dragon) == Some(&Val::Stamp(st))
    {
        return Ok(false);
    }
    let (gn, pips) = cost_of(g, p, c).parts();
    let paid = can_pay_price(g, p, c, gn, &pips, false) && pay_price(g, p, c, gn, &pips, false)?;
    if !paid {
        return Ok(false);
    }
    crate::glog!(g, "  {} casts {} from the graveyard (Rivaz of the Claw)", pname(g, p), cname(g, c));
    cast_card(g, p, c, "mgy", Ctx { rivaz_permission: Some(src), ..Ctx::default() })?;
    Ok(true)
}

/// the creature cast with Rivaz dies: its card is exiled (a trigger: it resolves once the card is in the graveyard)
pub fn rivaz_exile(g: &mut Game, m: PermId) -> Res {
    let (q, Some(c)) = (g.perm(m).orig, g.perm(m).phys.or(g.perm(m).cd)) else { return Ok(()) };
    if !trigger_window(g, g.perm(m).owner, Some(m), "exile it (cast from the graveyard with Rivaz)", Some(1.0))? {
        return Ok(());
    }
    if let Some(i) = g.player(q).gy.iter().rposition(|&x| x == c) {
        g.player_mut(q).gy.remove(i);
        g.player_mut(q).exile.push(c);
        crate::glog!(g, "    {} is exiled (Rivaz of the Claw)", cname(g, c));
    }
    Ok(())
}

fn rivaz_mana(_g: &Game, _p: PlayerId, _m: PermId) -> u32 {
    2
}

// ================================================================== Mox Jasper
/// Mox Jasper: mana only while you control a Dragon
fn jasper_mana(g: &Game, p: PlayerId, _m: PermId) -> u32 {
    g.player(p).perms.iter().any(|&x| live(g, x) && has_type(g, x, "dragon")) as u32
}

// ================================================================== Scion of Draco
fn draco_cost(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    -2 * crate::impls::partials::domain(g, p)
}

/// Each creature you control has vigilance if it's white, hexproof if blue, lifelink if black, first strike if red,
/// trample if green
fn draco_kw(g: &Game, src: Src, m: PermId, kw: Sym) -> bool {
    if !live(g, src) || g.perm(m).owner != owner(g, src) || !g.is_creature(m) {
        return false;
    }
    let col = match kw {
        "vigilance" => 'W',
        "hexproof" => 'U',
        "lifelink" => 'B',
        "first strike" => 'R',
        "trample" => 'G',
        _ => return false,
    };
    colors_of(g, m).has(col)
}

// ================================================================== Scion of the Ur-Dragon
/// {2}: the best Dragon creature card from the library into the graveyard, at the end-of-turn window, when Rivaz can
/// cast it on your next turn
fn scion_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if &*g.player(p).key == "scion_retired" {
        // --- scion: the retired Scion deck (a test seat) copies the Dragon
        return crate::impls::t6_scion::scion_options(g, src, p, post);
    }
    // --- urdragon: Scion of the Ur-Dragon is JD's commander (2026-11-30): copies on its own turn, a reanimation target
    // at the end of the turn before its own; the Rivaz branch below is unchanged
    if crate::impls::t45_urdragon_combos::scion_seat(g, p) {
        let o = crate::impls::t6_scion::urdragon_options(g, src, p, post)?;
        if post.is_some() || !o.is_empty() {
            return Ok(o);
        }
    }
    if post.is_some() || p != owner(g, src) || !live(g, src) || g.active == Some(p) || named(g, p, RIVAZ).is_empty() {
        return Ok(vec![]);
    }
    if !can_pay(g, p, 2, "", false) || g.player(p).gy.iter().any(|&c| dragon_creature_card(g, c)) {
        return Ok(vec![]);
    }
    if !g.player(p).library.iter().any(|&c| dragon_creature_card(g, c)) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 1.5,
        label: "Scion of the Ur-Dragon: a Dragon into the graveyard".into(),
        act: Some(Action::Ability { src, f: scion_go, arg: 0 }),
    }])
}

fn scion_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src) || !can_pay(g, p, 2, "", false) {
        return Ok(false);
    }
    if !pay(g, p, 2, "", false)?.ok() {
        return Ok(false);
    }
    if !ability_window(g, p, Some(src), "a Dragon into the graveyard", None, None)? {
        return Ok(true);
    }
    let dragon = |g: &Game, c: CardId| dragon_creature_card(g, c);
    let got = crate::engine::zones::search_cards(g, p, 1, "Scion of the Ur-Dragon", &dragon, &mut |g, cs| {
        crate::engine::zones::max_by(cs, |c| body_worth(g, p, c)).into_iter().collect()
    })?;
    for c in got {
        g.player_mut(p).gy.push(c);
        crate::glog!(g, "    {} puts {} into the graveyard (Scion of the Ur-Dragon)", pname(g, p), cname(g, c));
        if live(g, src) {
            crate::impls::t6_scion::become_copy(g, src, c); // "Scion becomes a copy of that card until end of turn"
        }
    }
    Ok(true)
}

// ================================================================== Tiamat
/// When Tiamat enters, if you cast it, search your library for up to five Dragon cards not named Tiamat that each have
/// different names, put them into your hand, then shuffle
fn tiamat_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m != src || p != owner(g, src) || !g.last_cast_etb {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "search for five Dragons", Some(6.0))? {
        return Ok(());
    }
    if crate::human::is_human(g, p) {
        let got = crate::human::choices::search(
            g,
            p,
            &|g, c| dragon_card(g, c) && cname(g, c) != TIAMAT,
            5,
            "Tiamat: search your library for a Dragon card with a different name",
            true,
        )?;
        for c in got {
            g.player_mut(p).hand.push(c);
            crate::engine::tutors::log_found(g, p, c, "hand", "Tiamat");
        }
        return Ok(());
    }
    let other = |g: &Game, c: CardId| dragon_card(g, c) && cname(g, c) != TIAMAT;
    let got = crate::engine::zones::search_cards(g, p, 5, "Tiamat", &other, &mut |g, cs| {
        let mut cs = cs.to_vec();
        cs.sort_by(|&a, &b| body_worth(g, p, b).total_cmp(&body_worth(g, p, a)));
        let mut got: Vec<CardId> = vec![];
        for c in cs {
            if got.len() < 5 && !got.iter().any(|&x| cname(g, x) == cname(g, c)) {
                got.push(c);
            }
        }
        got
    })?;
    for &c in &got {
        g.player_mut(p).hand.push(c);
        crate::engine::tutors::log_found(g, p, c, "hand", "Tiamat");
    }
    let names: Vec<&str> = got.iter().map(|&c| cname(g, c)).collect();
    crate::glog!(g, "    Tiamat finds {}", names.join(", "));
    Ok(())
}

// ================================================================== Ureni of the Unwritten
/// look at the top eight; you may put a Dragon creature card from among them onto the battlefield; the rest to the
/// bottom in a random order
fn ureni_dig(g: &mut Game, src: Src, p: PlayerId) -> Res {
    if !trigger_window(g, p, Some(src), "the top eight: a Dragon onto the battlefield", Some(5.0))? {
        return Ok(());
    }
    let n = g.player(p).library.len().min(8);
    let mut top: Vec<CardId> = (0..n).map(|_| g.player_mut(p).library.pop().unwrap()).collect();
    let ds: Vec<CardId> = top.iter().copied().filter(|&c| dragon_creature_card(g, c)).collect();
    let pick = crate::engine::zones::max_by(&ds, |c| body_worth(g, p, c));
    if let Some(c) = pick {
        top.retain(|&x| x != c);
    }
    g.rng.shuffle(&mut top);
    g.player_mut(p).library.splice(0..0, top);
    if let Some(c) = pick {
        crate::glog!(g, "    Ureni puts {} onto the battlefield", cname(g, c));
        enter(g, p, c, Enter::default())?;
    }
    Ok(())
}

fn ureni_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if m != src || p != owner(g, src) {
        return Ok(());
    }
    ureni_dig(g, src, p)
}

fn ureni_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if p == owner(g, src) && atk.contains(&src) {
        ureni_dig(g, src, p)?;
    }
    Ok(vec![])
}

// ================================================================== Dragonlord Silumgar
fn silumgar_targets(g: &Game, p: PlayerId, src: PermId) -> Vec<PermId> {
    g.players
        .iter()
        .filter(|pl| pl.alive)
        .flat_map(|pl| pl.perms.iter().copied())
        .filter(|&m| {
            let x = g.perm(m);
            x.on_bf
                && !x.phased
                && (g.is_creature(m) || crate::engine::chars::card_types(g, m).has(crate::cards::Types::PLANESWALKER))
                && !crate::dsl::has_kw(g, m, "shroud")
                && (x.owner == p || !crate::engine::values::untargetable(g, m))
                && !crate::engine::values::protected_from(g, m, colors_of(g, src))
        })
        .collect()
}

fn silumgar_etb(g: &mut Game, src: Src, p: PlayerId, m: PermId) -> Res {
    if src != m || owner(g, src) != p || silumgar_targets(g, p, src).is_empty() {
        return Ok(());
    }
    if !trigger_window(g, p, Some(src), "gain control of target creature or planeswalker", Some(6.0))?
        || !g.perm(src).on_bf
        || owner(g, src) != p
    {
        return Ok(());
    }
    let cs = silumgar_targets(g, p, src);
    let pick = if crate::human::is_human(g, p) {
        if cs.is_empty() {
            return Ok(());
        }
        crate::human::cards::pick_perm(
            g,
            p,
            "target",
            "Dragonlord Silumgar: gain control of which creature or planeswalker?",
            &cs,
            None,
        )?
    } else {
        let opps: Vec<_> = cs.into_iter().filter(|&m| owner(g, m) != p).collect();
        crate::engine::zones::max_by(&opps, |m| crate::engine::values::pval(g, m))
    };
    if let Some(t) = pick {
        let q = owner(g, t);
        if q != p {
            crate::ai::protect_response(g, q, t, "steal", Some(p), g.perm(src).cd)?;
        }
        if g.perm(src).on_bf && owner(g, src) == p && silumgar_targets(g, p, src).contains(&t) {
            crate::engine::control::steal(g, p, t, crate::engine::control::Duration::WhileControls(src))?;
        }
    }
    Ok(())
}

// ================================================================== Cosmic Cube
/// the greatest power among the creatures p attacks with, read as the trigger resolves: the attackers it was fired for
/// plus the attacking tokens card-code triggers made since (`Game::new_attackers`), those still on the battlefield, under
/// p's control and creatures, at their power now (anthems, counters and pumps count). No attacker left (combat ended, all
/// gone): 0, so only a spell of mana value 0 can be cast; a negative power stays negative
fn cube_cap(g: &Game, p: PlayerId, atk: &[PermId]) -> i32 {
    if g.end_combat {
        return 0; // Mandate of Peace: combat ended, nothing attacks
    }
    atk.iter()
        .chain(g.new_attackers.iter())
        .copied()
        .filter(|&m| live(g, m) && g.is_creature(m) && owner(g, m) == p)
        .map(|m| epow(g, m))
        .max()
        .unwrap_or(0)
}

/// may the AI cast card c off the Cube at all: a nonland card up to the mana value `cap` that no lock stops, other than
/// a counterspell, a wipe, removal with no worthwhile target or an X spell (`t0_stella::free_worth`), an Aura, a spell
/// whose increase or additional cost it can't pay (`cube_ai_pick`), Spark Double while the Garth line holds it back,
/// and Twinflame while that line is alive (a copy made mid-combat can't attack this combat anyway)
fn cube_wants(g: &Game, p: PlayerId, c: CardId, cap: i32) -> bool {
    let d = g.db.get(c);
    if crate::impls::draconic_visitor::held(g, p, c) {
        return false;
    }
    if d.land || d.cmc as i32 > cap || d.xcount > 0 || d.has_subtype("aura") || !castable(g, p, c, "lib") {
        return false;
    }
    if crate::engine::cast::ai_wastes_free_cast(g, p, c) {
        return false;
    }
    if (d.instant || d.sorcery) && crate::impls::t0_stella::free_worth(g, p, c).is_none() {
        return false;
    }
    if crate::impls::t45_urdragon_combos::scion_seat(g, p) {
        if &*d.name == "Spark Double" && crate::impls::t45_urdragon_combos::spark_hold(g, p) {
            return false;
        }
        if &*d.name == "Twinflame" && crate::impls::t45_urdragon_combos::garth_line_alive(g, p) {
            return false;
        }
    }
    true
}

/// the AI's card out of the top six (top first): the one `cube_wants` and it can pay for (the cost increase of
/// `cost_of_free`, the additional cost) worth most: its mana value (the mana saved) plus a tenth of its plan priority
fn cube_ai_pick(g: &mut Game, p: PlayerId, top: &[CardId], cap: i32) -> Res<Option<CardId>> {
    let mut best: Option<(CardId, f64)> = None;
    for &c in top {
        if !cube_wants(g, p, c, cap) {
            continue;
        }
        let n_cost = cost_of_free(g, p, c);
        if (n_cost.generic() > 0 || !n_cost.pips().is_empty()) && !can_pay_spell(g, p, c, &n_cost, false) {
            continue;
        }
        if g.db.get(c).has_dsl() && !additional_cost(g, p, c, true)? {
            continue;
        }
        let k = g.db.get(c).cmc as f64 + card_worth(g, p, c, false).max(0.0) / 10.0;
        if best.is_none_or(|b| k > b.1) {
            best = Some((c, k));
        }
    }
    Ok(best.map(|b| b.0))
}

/// Whenever you attack, look at the top six cards of your library. You may cast a spell from among them with mana value
/// less than or equal to the greatest power among attacking creatures you control without paying its mana cost. Put the
/// rest on the bottom of your library in a random order.
///
/// The guard uses the controller the trigger stored (`trigger_controller`), not whether the Cube is still out: the
/// ability resolves if the Cube is bounced in response. Order: the six are chosen from while they are still in the
/// library (`garth_line_alive` reads it); the rest go to the bottom BEFORE the spell is cast, since the spell resolves
/// after the ability has finished (a tutor cast off the Cube searches the library without the five); a cost increase is
/// paid first, while the card can still go to the bottom if it isn't (it can't vanish).
fn cube_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    let o = crate::engine::hooks::trigger_controller(g, src);
    if p != o || atk.is_empty() {
        return Ok(vec![]);
    }
    if !trigger_window(g, o, Some(src), "look at the top six: cast one free", Some(5.0))? {
        return Ok(vec![]);
    }
    g.player_mut(o).stat("jr_cube_trigger", 1);
    let cap = cube_cap(g, o, atk);
    let n = g.player(o).library.len().min(6);
    if n == 0 {
        return Ok(vec![]);
    }
    let top: Vec<CardId> = g.player(o).library.iter().rev().take(n).copied().collect(); // top first
    let person = crate::human::is_human(g, o);
    // the pick, its choices and its payments; None: nothing is cast and all of the six go to the bottom
    let mut chosen: Option<(CardId, Ctx, Option<crate::human::specs::Costs>)> = None;
    if person {
        if let Some((c, ctx, costs)) = crate::human::urdragon::cube_choose(g, o, &top, cap)? {
            chosen = Some((c, ctx, Some(costs)));
        }
    } else if let Some(c) = cube_ai_pick(g, o, &top, cap)? {
        let ctx = if g.db.get(c).perm { Ctx::default() } else { spell_targets(g, o, c, None) };
        // (the mana of the taxes leaves what the spell's additional cost takes)
        let tax = cost_of_free(g, o, c);
        let held = reserve::hold_for(g, o, c, &tax, false, |g| additional_cost(g, o, c, true))?.unwrap_or_default();
        // (asked before anything is paid: a tax on it would otherwise be lost)
        if !crate::ai::guards::kills_caster(g, o, c, |h| cast_card(h, o, c, "lib", ctx.clone()))
            && reserve::holding(g, o, held, |g| crate::engine::cast::pay_free_resolving(g, o, c, "lib"))?.ok()
        {
            chosen = Some((c, ctx, None));
        }
    }
    // a lock that came up while it was paid for, or a cast that would kill: it goes to the bottom with the others
    let refused = |g: &Game, x: &(CardId, Ctx, Option<crate::human::specs::Costs>)| {
        !castable(g, o, x.0, "lib")
            || crate::ai::guards::kills_caster(g, o, x.0, |h| cast_card(h, o, x.0, "lib", x.1.clone()))
    };
    if chosen.as_ref().is_some_and(|x| refused(g, x)) {
        chosen = None;
    }
    // the six leave the library; the rest go to the bottom in a random order, then the spell is cast
    let mut rest = crate::impls::t0_captain::pop_top(g, o, n);
    if let Some((c, _, _)) = &chosen
        && let Some(i) = rest.iter().position(|x| x == c)
    {
        rest.remove(i);
    }
    crate::impls::t0_captain::bottom_random(g, o, rest);
    let Some((c, ctx, costs)) = chosen else { return Ok(vec![]) };
    let spent = crate::engine::cast::take_mana_record(g, o);
    let mut ctx = ctx;
    match costs {
        Some(costs) => crate::human::specs::pay_costs(g, o, c, &costs)?,
        None if crate::engine::cast::has_compiled_cost(g, c) => {
            crate::engine::cast::additional_cost_ctx(g, o, c, false, &mut ctx)?;
            ctx.extra_paid = true;
        }
        None => {}
    }
    crate::engine::cast::put_mana_record(g, spent);
    let mv = g.db.get(c).cmc as i64;
    crate::glog!(g, "    {} casts {} free (Cosmic Cube, up to mana value {})", pname(g, o), cname(g, c), cap);
    g.player_mut(o).stat("jr_cube_cast", 1);
    g.player_mut(o).stat("jr_cube_mv", mv);
    // not cast, it goes to the bottom with the others (a countered spell was cast)
    if !crate::engine::cast::cast_outcome(g, o, c, "lib", ctx)?.was_cast() {
        g.player_mut(o).exile.take(c);
        g.player_mut(o).library.insert(0, c);
    }
    Ok(vec![])
}

// ================================================================== registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    if db.id("Dragonlord Silumgar").is_some() {
        r.card(db, "Dragonlord Silumgar")?.etb = Some(silumgar_etb);
    }
    let has = |n: &str| db.id(n).is_some();
    if has(UR_DRAGON) {
        let c = r.card(db, UR_DRAGON)?;
        c.attack = Some(ur_attack);
        c.attack_counts = Some(ur_counts);
    }
    if has(BRASS) {
        r.card(db, BRASS)?.combat_damage = Some(brass_damage);
    }
    if has(COPPER) {
        r.card(db, COPPER)?.combat_damage = Some(copper_damage);
    }
    if has(GOLD) {
        r.card(db, GOLD)?.combat_damage = Some(gold_damage);
    }
    if has(SILVER) {
        r.card(db, SILVER)?.combat_damage = Some(silver_damage);
    }
    if has(CALL) {
        r.card(db, CALL)?.upkeep = Some(call_upkeep);
    }
    if has(HOARD) {
        let c = r.card(db, HOARD)?;
        c.etb = Some(hoard_etb);
        c.options = Some(hoard_options);
    }
    if has(HAVEN) {
        let c = r.card(db, HAVEN)?;
        c.land_cols = Some(haven_colors);
        c.land_options = Some(haven_options);
    }
    if has(MAELSTROM) {
        let c = r.card(db, MAELSTROM)?;
        c.land_cols = Some(maelstrom_colors);
        c.land_options = Some(maelstrom_options);
    }
    if has(COURSER) {
        r.card(db, COURSER)?.etb = Some(courser_etb);
    }
    if has(KLAUTH) {
        r.card(db, KLAUTH)?.attack = Some(klauth_attack);
    }
    if has(LATHLISS) {
        let c = r.card(db, LATHLISS)?;
        c.etb = Some(lathliss_etb);
        c.options = Some(lathliss_options);
    }
    if has(MIIRYM) {
        r.card(db, MIIRYM)?.etb = Some(miirym_etb);
    }
    if has(MOROPHON) {
        r.card(db, MOROPHON)?.as_enters = Some(morophon_as);
        r.creature_pt.push(morophon_pt);
    }
    if has(JASPER) {
        r.card(db, JASPER)?.dyn_mana_perm = Some(jasper_mana);
    }
    if has(RITH) {
        r.card(db, RITH)?.end_step = Some(rith_end);
    }
    if has(RIVAZ) {
        let c = r.card(db, RIVAZ)?;
        c.options = Some(rivaz_options);
        c.dyn_mana_perm = Some(rivaz_mana);
    }
    if has(THRONE) {
        r.card(db, THRONE)?.as_enters = Some(throne_as);
    }
    if has(DRACO) {
        let c = r.card(db, DRACO)?;
        c.self_cost = Some(draco_cost);
        c.grant_kw = Some(draco_kw);
    }
    if has(SCION) {
        r.card(db, SCION)?.options = Some(scion_options);
    }
    if has(TIAMAT) {
        r.card(db, TIAMAT)?.etb = Some(tiamat_etb);
    }
    if has(URENI) {
        let c = r.card(db, URENI)?;
        c.etb = Some(ureni_etb);
        c.attack = Some(ureni_attack);
    }
    if has(INCUBATOR) {
        let c = r.card(db, INCUBATOR)?;
        c.as_enters = Some(incubator_as);
        c.cost = Some(incubator_cost);
    }
    if has(CUBE) {
        let c = r.card(db, CUBE)?;
        c.attack = Some(cube_attack);
        c.pval = Some(5.0); // PROVISIONAL threat value: without it the artifact rates near 0 and removal ignores it
    }
    Ok(())
}
