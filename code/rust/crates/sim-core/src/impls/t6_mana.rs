//! Tier 6 "mana" batch: the mana rocks, rituals, dorks and mana-adjacent artifacts of the Tier 6 decks that the
//! compiled Oracle text and the engine's tags don't cover (the audit verdicts are in data/card_overrides.toml; each
//! card's doc comment says how it is modeled and what is left out; what needs the shared engine is in
//! rust/agents/engine-needs-mana.md).

use super::partials::at_once;
use crate::ai::brain::do_cast;
use crate::cards::{CardDb, Colors, Types};
use crate::engine::life::lose_life;
use crate::engine::mana::{Source, Unit, mana_units, plan_pay};
use crate::engine::mana::{can_pay, pay};
use crate::engine::pool::Kind;
use crate::engine::stack::{ability_window, ability_window_card, may_window_ask, trigger_window};
use crate::engine::tutors::card_worth;
use crate::engine::values::{epow, pval};
use crate::engine::zones::{die, draw, max_by, min_by};
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt, Registry, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::impls::lands::{can_pay_without, pay_without};

use crate::engine::values::is_artifact_perm as is_artifact;
use crate::impls::yshtola::{stolen_worth, take_card};
use crate::state::{Ctx, DataKey, Game, Val};
use crate::sym::Sym;
use crate::sym::intern;
use crate::tag::Tag;

fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn ability(utility: f64, label: &str, src: PermId, f: crate::hooks::AbilityFn, arg: i64) -> Opt {
    Opt { utility, label: label.into(), act: Some(Action::Ability { src, f, arg }) }
}

// ================================================================== Chromatic Star
/// **Chromatic Star** ({1} artifact): {1}, {T}, sacrifice: one mana of any colour (a mana ability: floating mana of
/// any colour of the player's identity); when it is put into a graveyard from the battlefield, draw a card (any way
/// it dies: sacrificed or destroyed). The AI cracks it for the card in the second main phase or the end-of-turn
/// window when it has a spare {1}. The data override drops the old `rock` tag: Star is not a free mana rock.
fn star_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post == Some(false)
        || !live(g, src)
        || owner(g, src) != p
        || g.perm(src).tapped
        || !crate::engine::mana::can_pay_tapping(g, p, &[src], 1, "")
    {
        return Ok(vec![]);
    }
    Ok(vec![ability(1.0, "crack Chromatic Star", src, star_go, 0)])
}

fn star_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src) || owner(g, src) != p || g.perm(src).tapped {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    if !pay(g, p, 1, "", false)?.ok() {
        g.perm_mut(src).tapped = false;
        return Ok(false);
    }
    crate::glog!(g, "  {} cracks Chromatic Star", g.player(p).name);
    die(g, src, "sac")?;
    g.player_mut(p).mana.add(Kind::Any, 1);
    Ok(true)
}

/// when it is put into a graveyard from the battlefield: draw a card
fn star_dies(g: &mut Game, _src: Src, m: PermId, _cause: Sym) -> Res {
    let o = owner(g, m);
    if trigger_window(g, o, Some(m), "draw a card", None)? {
        draw(g, o, 1, false)?;
    }
    Ok(())
}

// ================================================================== Manifold Key
/// how much mana tapping artifact m makes (its `rock` tag, or the card code's own count), 0 if it makes none
fn rock_amt(g: &Game, p: PlayerId, m: PermId) -> u32 {
    let Some(c) = g.perm(m).cd else { return 0 };
    let Some(rock) = g.db.get(c).tags.str(Tag::Rock) else { return 0 };
    let a = rock.split_once(':').map_or(rock, |x| x.0);
    crate::cardcode::dyn_mana_perm(g, p, m).unwrap_or_else(|| a.parse().unwrap_or(1))
}

/// the tapped mana artifact worth untapping: it must make two or more mana (untapping pays back the {1} and more)
fn key_untap_target(g: &Game, p: PlayerId, key: PermId) -> Option<PermId> {
    let cs: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| m != key && live(g, m) && g.perm(m).tapped && is_artifact(g, m) && rock_amt(g, p, m) >= 2)
        .collect();
    max_by(&cs, |m| rock_amt(g, p, m) as f64)
}

/// the creature that gets "can't be blocked" before combat: the biggest untapped attacker (three or more power) when
/// the opponents have an untapped blocker (the same pick as Amphin Pathmage's)
fn key_unblockable_target(g: &Game, p: PlayerId) -> Option<PermId> {
    let blockers =
        g.opps(p).any(|q| g.player(q).perms.iter().any(|&m| live(g, m) && g.is_creature(m) && !g.perm(m).tapped));
    if !blockers {
        return None;
    }
    let st = g.turn_stamp();
    let cs: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            live(g, m)
                && g.is_creature(m)
                && !x.tapped
                && !x.sick
                && !x.noatk
                && x.data.get(DataKey::Unbl) != Some(&Val::Stamp(st))
                && epow(g, m) >= 3
        })
        .collect();
    max_by(&cs, |m| epow(g, m) as f64)
}

/// **Manifold Key** ({1} artifact): {1}, {T}: untap another target artifact (the AI untaps a tapped mana artifact
/// that makes two or more mana: Sol Ring, Basalt Monolith, Grim Monolith ... when it holds a spell); {3}, {T}: target
/// creature can't be blocked this turn (before combat, on the biggest attacker, when blockers are untapped).
fn key_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none() || !live(g, src) || owner(g, src) != p || g.perm(src).tapped {
        return Ok(vec![]);
    }
    let mut o = vec![];
    if crate::engine::mana::can_pay_tapping(
        g,
        p,
        &[src],
        crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0),
        "",
    ) && key_untap_target(g, p, src).is_some()
        && g.player(p).hand.iter().any(|&c| !g.db.get(c).land)
    {
        o.push(ability(2.0, "untap an artifact (Manifold Key)", src, key_untap, 0));
    }
    if post == Some(false)
        && g.active == Some(p)
        && crate::engine::mana::can_pay_tapping(
            g,
            p,
            &[src],
            crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 3, 0),
            "",
        )
        && key_unblockable_target(g, p).is_some()
    {
        o.push(ability(2.0, "unblockable (Manifold Key)", src, key_unblock, 0));
    }
    Ok(o)
}

fn key_untap(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src) || owner(g, src) != p || g.perm(src).tapped {
        return Ok(false);
    }
    let Some(t) = key_untap_target(g, p, src) else { return Ok(false) };
    g.perm_mut(src).tapped = true;
    if !pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0), "", false)?.ok() {
        g.perm_mut(src).tapped = false;
        return Ok(false);
    }
    if !ability_window(g, p, Some(src), "untap an artifact", None, None)? {
        return Ok(true);
    }
    if live(g, t) {
        g.perm_mut(t).tapped = false;
        crate::glog!(g, "    Manifold Key untaps {}", g.perm(t).name);
    }
    Ok(true)
}

fn key_unblock(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src) || owner(g, src) != p || g.perm(src).tapped {
        return Ok(false);
    }
    let Some(t) = key_unblockable_target(g, p) else { return Ok(false) };
    g.perm_mut(src).tapped = true;
    if !pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 3, 0), "", false)?.ok() {
        g.perm_mut(src).tapped = false;
        return Ok(false);
    }
    if !ability_window(g, p, Some(src), "can't be blocked", None, None)? {
        return Ok(true);
    }
    let st = g.turn_stamp();
    g.perm_mut(t).data.set(DataKey::Unbl, Val::Stamp(st));
    crate::glog!(g, "    {} can't be blocked this turn (Manifold Key)", g.perm(t).name);
    Ok(true)
}

// ================================================================== Honor-Worn Shaku
/// the legendary permanents p could tap to untap Shaku: untapped, not mana sources themselves, and not a creature
/// that could still attack or block usefully (a summoning-sick one is fine: it is tapped only until p's next untap)
fn shaku_legends(g: &Game, p: PlayerId, shaku: PermId) -> Vec<PermId> {
    g.player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            let x = g.perm(m);
            let Some(c) = x.cd else { return false };
            let d = g.db.get(c);
            m != shaku
                && live(g, m)
                && !x.tapped
                && d.tag(Tag::Leg)
                && d.tags.str(Tag::Rock).is_none()
                && d.tags.str(Tag::Dork).is_none()
                && (!g.is_creature(m) || x.sick)
        })
        .collect()
}

/// **Honor-Worn Shaku** ({3} artifact): {T}: add {C}; tap an untapped legendary permanent you control: untap it. The
/// mana count is 1 plus one per legendary permanent that can be tapped for the untap (each untap makes another {C}).
fn shaku_mana(g: &Game, p: PlayerId, m: PermId) -> u32 {
    1 + shaku_legends(g, p, m).len() as u32
}

/// tapped for n mana: the extra n - 1 are paid by tapping the least useful legendary permanents
fn shaku_tap(g: &mut Game, p: PlayerId, m: PermId, used: u32) -> Res {
    g.perm_mut(m).tapped = false; // untapped by the ability each time, then tapped for mana again: it ends tapped
    for _ in 1..used {
        let ls = shaku_legends(g, p, m);
        if let Some(l) = min_by(&ls, |l| pval(g, l)) {
            g.perm_mut(l).tapped = true;
        }
    }
    g.perm_mut(m).tapped = true;
    Ok(())
}

/// mana a source makes only as it is used (Honor-Worn Shaku: each extra {C} costs tapping another legend), so a
/// payment that uses less leaves nothing to float (`mana::pay`)
pub fn mana_on_demand(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| &*g.db.get(c).name == "Honor-Worn Shaku")
}

// ================================================================== Metalworker
/// **Metalworker** ({3} artifact creature, 1/2): {T}: reveal any number of artifact cards in your hand; add {C}{C}
/// for each. The mana count is twice the artifact cards in hand (a dork tag in the data override makes it a mana
/// creature: summoning sick the turn it arrives). Limitation: if the caster takes the artifact being cast out of the
/// hand before paying, that card is not counted.
fn metalworker_mana(g: &Game, p: PlayerId, _m: PermId) -> u32 {
    2 * g.player(p).hand.iter().filter(|&&c| g.db.get(c).types.has(Types::ARTIFACT)).count() as u32
}

// ================================================================== Treasonous Ogre
/// the AI never pays life for Treasonous Ogre's mana below this life total
const OGRE_LIFE_FLOOR: i32 = 10;

/// **Treasonous Ogre** ({3}{R}, 2/3): dethrone (the engine's keyword); pay 3 life: add {R}. The mana ability is an
/// extra mana unit of red whose count is the number of 3-life payments above `OGRE_LIFE_FLOOR` (at most ten); the
/// payment planner takes lands and rocks first (the unit makes several mana, so it ranks last for small costs) and
/// paying with it costs 3 life per mana (`ogre_tap`). Offered only while the Ogre is untapped (an attacking Ogre
/// does not offer it). The compiled "pay 3 life: floating mana" ability is dropped by the data override, so the AI
/// no longer burns life for mana nobody is waiting to spend.
fn ogre_mana(g: &Game, src: Src, p: PlayerId, _u: &[Unit]) -> Vec<Unit> {
    if !live(g, src) || g.perm(src).tapped {
        return vec![];
    }
    let k = ((g.player(p).life - OGRE_LIFE_FLOOR) / 3).clamp(0, 10) as u32;
    if k == 0 {
        return vec![];
    }
    vec![Unit::free(Source::Perm(src), Colors::from_letters("R"), k)]
}

/// the Ogre's mana was used (the Ogre does not tap): the 3 life per mana is paid with the other mana costs
/// (`mana::spend_unit`)
fn ogre_tap(g: &mut Game, p: PlayerId, m: PermId, used: u32) -> Res {
    g.perm_mut(m).tapped = false;
    crate::glog!(g, "    {} pays {} life for Treasonous Ogre's mana", g.player(p).name, 3 * used);
    Ok(())
}

// ================================================================== _____ Goblin
/// the red mana the name sticker makes: one per unique vowel (A, E, I, O, U, Y) on it. The sticker sheets are chosen
/// before the game and the sim has no sheets, so it assumes the Tier 6 primer's guaranteed floor of four unique
/// vowels (the best nine sheets give at least {R}{R}{R}{R}).
const GOBLIN_VOWELS: u32 = 4;

/// **_____ Goblin** ({2}{R}, 2/2): when it enters, you may put a name sticker on it; add {R} for each unique vowel on
/// the sticker (Approximate: always four, see `GOBLIN_VOWELS`; the mana floats as red).
fn goblin_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if trigger_window(g, o, Some(src), "put a name sticker on it, add R for each unique vowel", None)? {
        g.player_mut(o).mana.add(Kind::R, GOBLIN_VOWELS);
        crate::glog!(g, "    {} adds {} red (_____ Goblin's name sticker)", g.player(o).name, GOBLIN_VOWELS);
    }
    Ok(())
}

// ================================================================== Jeweled Amulet
/// the colour of the mana the Amulet noted ("C" for colourless), if it holds a charge counter
fn amulet_noted(g: &Game, m: PermId) -> Option<Sym> {
    match g.perm(m).data.get(DataKey::Charge) {
        Some(Val::Str(s)) => Some(*s),
        _ => None,
    }
}

/// **Jeweled Amulet** ({0} artifact): {1}, {T}: put a charge counter on it and note the type of mana spent (only with
/// no charge counter); {T}, remove a charge counter: add one mana of the last noted type. The charge is kept in the
/// permanent's data as the noted type (a colour letter, or "C"); the mana is a unit of that colour that the payment
/// planner can use while the Amulet is untapped and charged. The data override drops the old free colourless `rock`
/// tag. The AI charges it in the second main phase or the end-of-turn window with a spare {1}, spending a source of
/// the colour it wants noted (the one the payment planner would tap).
fn amulet_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let human = crate::human::is_human(g, p);
    if (post == Some(false) && !human) // (a person may charge it whenever they can pay)
        || !live(g, src)
        || owner(g, src) != p
        || g.perm(src).tapped
        || amulet_noted(g, src).is_some()
        || !crate::engine::mana::can_pay_tapping(
            g,
            p,
            &[src],
            crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0),
            "",
        )
    {
        return Ok(vec![]);
    }
    Ok(vec![ability(0.8, "charge Jeweled Amulet", src, amulet_charge, 0)])
}

/// the type of the mana the planner would spend on one generic: its colour letter, or "C"
fn spent_type(g: &Game, p: PlayerId) -> Option<&'static str> {
    let u = mana_units(g, p, false);
    let (used, _) = plan_pay(g, &u, 1, "")?;
    let w = u.iter().zip(used).find(|x| x.1 > 0)?.0;
    Some(["W", "U", "B", "R", "G"].into_iter().find(|c| w.colours().has(c.chars().next().unwrap())).unwrap_or("C"))
}

/// the colour the AI's hand asks for most that it can spend now
fn wanted_colour(g: &Game, p: PlayerId) -> Option<&'static str> {
    let need = |c: &str| g.player(p).hand.iter().map(|&x| g.db.get(x).pips.matches(c).count()).sum::<usize>();
    let mut best: Option<(&'static str, usize)> = None;
    for c in ["W", "U", "B", "R", "G"] {
        let n = need(c);
        if n > 0 && can_pay(g, p, 0, c, false) && best.is_none_or(|b| n > b.1) {
            best = Some((c, n));
        }
    }
    best.map(|b| b.0)
}

/// a person picks which mana of their pool pays the activation; its type is what gets noted (None: backed out)
fn person_spends(g: &mut Game, p: PlayerId) -> Res<Option<&'static str>> {
    const TYPES: [(&str, &str); 6] =
        [("W", "white"), ("U", "blue"), ("B", "black"), ("R", "red"), ("G", "green"), ("C", "colorless")];
    let pool = g.player(p).pool.m;
    // mana "of any colour" (slot 6) may be spent as any of the five
    let have: Vec<usize> = (0..6).filter(|&i| pool[i] > 0 || (i < 5 && pool[6] > 0)).collect();
    if have.is_empty() {
        return Ok(None);
    }
    let labels: Vec<String> = have.iter().map(|&i| TYPES[i].1.to_string()).collect();
    let prompt = "Jeweled Amulet: which mana do you spend? (it notes the type)";
    let Some(k) = crate::human::choices::choose(g, p, "choose", prompt, &labels, Some("cancel"), None)? else {
        return Ok(None);
    };
    let i = have[k];
    let slot = if pool[i] > 0 { i } else { 6 };
    g.player_mut(p).pool.spend_on_ability(slot);
    Ok(Some(TYPES[i].0))
}

fn amulet_charge(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src) || owner(g, src) != p || g.perm(src).tapped || amulet_noted(g, src).is_some() {
        return Ok(false);
    }
    let cost = crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 1, 0);
    let kind = if crate::human::is_human(g, p) {
        let Some(kind) = person_spends(g, p)? else { return Ok(true) };
        if cost > 1 {
            if !pay(g, p, cost - 1, "", false)?.ok() {
                return Ok(false);
            }
        }
        kind
    } else if let Some(c) = wanted_colour(g, p) {
        if !pay(g, p, cost.saturating_sub(1), c, false)?.ok() {
            return Ok(false);
        }
        c
    } else {
        let Some(kind) = spent_type(g, p) else { return Ok(false) };
        if !pay(g, p, cost, "", false)?.ok() {
            return Ok(false);
        }
        kind
    };
    g.perm_mut(src).tapped = true;
    g.perm_mut(src).data.set(DataKey::Charge, Val::Str(intern(kind)));
    crate::glog!(g, "  {} charges Jeweled Amulet (noting {})", g.player(p).name, kind);
    Ok(true)
}

/// the charged, untapped Amulet makes one mana of the noted type
fn amulet_mana(g: &Game, src: Src, _p: PlayerId, _u: &[Unit]) -> Vec<Unit> {
    if !live(g, src) || g.perm(src).tapped {
        return vec![];
    }
    match amulet_noted(g, src) {
        Some(s) => {
            let cols = if &*s == "C" { Colors::NONE } else { Colors::from_letters(&s) };
            vec![Unit::free(Source::Perm(src), cols, 1)]
        }
        None => vec![],
    }
}

/// tapped for its mana: the charge counter is removed
fn amulet_tap(g: &mut Game, _p: PlayerId, m: PermId, _used: u32) -> Res {
    g.perm_mut(m).data.set(DataKey::Charge, Val::None);
    Ok(())
}

// ================================================================== Grinding Station
/// **Grinding Station** ({2} artifact): {T}, sacrifice an artifact: target player mills three cards (the compiled
/// ability); whenever an artifact enters (any player's, itself included), you may untap this artifact (a person is
/// asked; the AI always does when it is tapped).
fn station_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if !live(g, src) || !g.perm(src).tapped || !is_artifact(g, m) {
        return Ok(());
    }
    let o = owner(g, src);
    let prompt = "Grinding Station: untap it?";
    if may_window_ask(g, o, Some(src), "untap Grinding Station", None, prompt)? && live(g, src) {
        g.perm_mut(src).tapped = false;
        crate::glog!(g, "    Grinding Station untaps ({} entered)", g.perm(m).name);
    }
    Ok(())
}

// ================================================================== Monumental Henge
/// a historic card: an artifact, a legendary card or a Saga
fn historic(g: &Game, c: CardId) -> bool {
    let d = g.db.get(c);
    d.types.has(Types::ARTIFACT) || d.tag(Tag::Leg) || d.has_subtype("saga")
}

/// **Monumental Henge** (land): enters tapped unless you control a Plains (the engine's enters rule); {T}: add {W};
/// {2}{W}{W}, {T}: look at the top five cards of your library, you may reveal a historic card from among them and
/// put it into your hand, the rest go to the bottom in a random order. The AI uses it in the second main phase or
/// the end-of-turn window with the mana to spare, when a historic card is on top (it looks at the real top five).
fn henge_options(g: &mut Game, l: PermId, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post == Some(false) || g.perm(l).tapped || !crate::ai::guards::may_draw_keeping(g, p, 1, 5) {
        return Ok(vec![]);
    }
    if !can_pay_without(g, p, l, 2, "WW") {
        return Ok(vec![]);
    }
    let top = g.player(p).library.iter().rev().take(5).copied().collect::<Vec<_>>();
    if !top.iter().any(|&c| historic(g, c)) {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: if post == Some(true) { 0.7 } else { 1.2 },
        label: "Monumental Henge digs for a historic card".into(),
        act: Some(Action::Plan { f: henge_go, arg: l.0 as i64 }),
    }])
}

fn henge_go(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let l = PermId(arg as u32);
    if !g.player(p).lands.contains(&l) || g.perm(l).tapped || !pay_without(g, p, l, 2, "WW")? {
        return Ok(false);
    }
    g.perm_mut(l).tapped = true;
    crate::glog!(g, "  {} activates Monumental Henge", g.player(p).name);
    let cd = g.perm(l).card();
    if !ability_window_card(g, p, cd, "look at the top five cards", None, None)? {
        return Ok(true);
    }
    let n = g.player(p).library.len().min(5);
    let top: Vec<CardId> = (0..n).map(|_| g.player_mut(p).library.pop().unwrap()).collect();
    let pick =
        max_by(&top.iter().copied().filter(|&c| historic(g, c)).collect::<Vec<_>>(), |c| card_worth(g, p, c, false));
    let mut rest = top;
    if let Some(c) = pick {
        rest.retain(|&x| x != c);
        g.player_mut(p).hand.push(c);
        crate::glog!(g, "    Monumental Henge: {} to hand", g.db.get(c).name);
    }
    g.rng.shuffle(&mut rest);
    g.player_mut(p).library.splice(0..0, rest);
    Ok(true)
}

// ================================================================== Apple of Eden, Isu Relic
/// the opponent whose hand the Apple takes: the one holding the most nonland cards (at least two)
fn apple_target(g: &Game, p: PlayerId) -> Option<PlayerId> {
    let n = |q: PlayerId| g.player(q).hand.iter().filter(|&&c| !g.db.get(c).land).count();
    let qs: Vec<PlayerId> = crate::engine::values::target_opponents(g, p, crate::cards::Colors::NONE)
        .into_iter()
        .filter(|&q| !crate::human::is_human(g, q) && n(q) >= 2)
        .collect();
    max_by(&qs, |q| n(q) as f64)
}

/// **Apple of Eden, Isu Relic** ({4} legendary artifact): {T}, pay 4 life, sacrifice it (sorcery speed): look at target
/// opponent's hand and exile those cards face down; you may play them this turn, spending mana as though it were any
/// type; whenever you play a land or cast a spell this way its owner draws a card; at the next end step the cards
/// return to their owner's hand. Approximate: the cards are taken like Opposition Agent's (held in your hand, any-type
/// mana) and the AI casts what it can right away, best first, as a burst while the ability resolves; then the rest
/// return at once and each cast spell's owner draws. Lands stay in the owner's hand (a taken land would become one
/// of the thief's lands), so no land is played and no land draw happens. Used at the AI's sorcery speed with life
/// above 15 and mana to cast something.
fn apple_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    if post.is_none()
        || !live(g, src)
        || owner(g, src) != p
        || g.active != Some(p)
        || g.perm(src).tapped
        || g.player(p).life < 16
        || !crate::engine::mana::can_pay_life(g, p, 4)
    {
        return Ok(vec![]);
    }
    let Some(q) = apple_target(g, p) else { return Ok(vec![]) };
    // the Apple's {T} and sacrifice are costs: its own mana can't pay for anything, and it makes none
    if !can_pay(g, p, crate::impls::t45_urza_yawgmoth::artifact_cost(g, p, 3, 0), "", false) {
        return Ok(vec![]);
    }
    let n = g.player(q).hand.iter().filter(|&&c| !g.db.get(c).land).count().min(4);
    Ok(vec![ability(1.0 + 0.4 * n as f64, "Apple of Eden", src, apple_go, 0)])
}

fn apple_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src)
        || owner(g, src) != p
        || g.perm(src).tapped
        || g.player(p).life < 5
        || !crate::engine::mana::can_pay_life(g, p, 4)
    {
        return Ok(false);
    }
    // a person names the opponent; the AI takes the fullest hand
    let target = if crate::human::is_human(g, p) {
        crate::human::choices::target_opponent(g, p, "Apple of Eden", crate::cards::Colors::NONE)?
    } else {
        apple_target(g, p)
    };
    let Some(q) = target else { return Ok(false) };
    g.perm_mut(src).tapped = true;
    lose_life(g, p, 4, Some(p), "other", Some(true))?;
    crate::glog!(g, "  {} uses Apple of Eden on {}'s hand", g.player(p).name, g.player(q).name);
    die(g, src, "sac")?;
    if !ability_window(g, p, Some(src), "exile an opponent's hand, play it", None, None)? {
        return Ok(true);
    }
    let taken: Vec<CardId> = g.player(q).hand.iter().copied().filter(|&c| !g.db.get(c).land).collect();
    for &c in &taken {
        if let Some(i) = g.player(q).hand.iter().position(|&x| x == c) {
            g.player_mut(q).hand.remove(i);
        }
        take_card(g, p, c, q, "Apple of Eden");
    }
    // play them this turn: the best castable first
    let mut tried: Vec<CardId> = vec![];
    for _ in 0..taken.len() * 2 {
        let held: Vec<CardId> = taken
            .iter()
            .copied()
            .filter(|c| g.player(p).hand.contains(c) && !tried.contains(c) && stolen_worth(g, p, *c) > 0.0)
            .collect();
        let Some(c) = max_by(&held, |c| stolen_worth(g, p, c)) else { break };
        tried.push(c);
        do_cast(g, p, c, Some("hand"))?;
        if g.over || !g.player(p).alive {
            return Ok(true);
        }
    }
    // the end step: what wasn't played returns; the owner draws for each card played
    let mut played = 0;
    for &c in &taken {
        if g.player(p).hand.contains(&c) {
            let pl = g.player_mut(p);
            remove_first(&mut pl.hand, c);
            pl.stolen.shift_remove(&c);
            pl.end_taken(c);
            g.player_mut(q).hand.push(c);
        } else {
            played += 1;
        }
    }
    if played > 0 && g.player(q).alive {
        crate::glog!(g, "    {} draws {} (Apple of Eden)", g.player(q).name, played);
        draw(g, q, played, false)?;
    }
    Ok(true)
}

fn remove_first(v: &mut Vec<CardId>, c: CardId) {
    if let Some(i) = v.iter().position(|&x| x == c) {
        v.remove(i);
    }
}

// ================================================================== Desperate Ritual
/// **Desperate Ritual** ({1}{R} Arcane instant): add {R}{R}{R} (floating red mana). Splice onto Arcane is not
/// modeled: no other Arcane spell is played alongside it in any deck (Godo is the only deck that plays it). Like
/// Cabal Ritual, the AI casts it only through a deck plan (priority 0).
fn desperate_ritual(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    g.player_mut(p).mana.add(Kind::R, 3);
    crate::glog!(g, "    {} adds RRR (Desperate Ritual)", g.player(p).name);
    Ok("gy")
}

// ================================================================== Rite of Flame
/// **Rite of Flame** ({R} sorcery): add {R}{R}, then {R} for each card named Rite of Flame in each graveyard (the
/// copies already there: this one is still on the stack). Floating red mana; the AI casts it only through a deck plan.
fn rite_of_flame(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &Ctx) -> Res<Sym> {
    let copies = g.players.iter().flat_map(|q| q.gy.iter()).filter(|&&x| &*g.db.get(x).name == "Rite of Flame").count();
    g.player_mut(p).mana.add(Kind::R, 2 + copies as u32);
    crate::glog!(g, "    {} adds {} red (Rite of Flame)", g.player(p).name, 2 + copies);
    Ok("gy")
}

fn zero_prio(_g: &Game, _p: PlayerId, _c: CardId) -> i32 {
    0
}

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, "Chromatic Star")?;
    c.options = Some(star_options);
    c.self_dies = Some(star_dies);
    at_once(c, Event::SelfDies, false);
    let c = r.card(db, "Desperate Ritual")?;
    c.resolve = Some(desperate_ritual);
    c.prio = Some(zero_prio);
    r.card(db, "Manifold Key")?.options = Some(key_options);
    let c = r.card(db, "Honor-Worn Shaku")?;
    c.dyn_mana_perm = Some(shaku_mana);
    c.on_tap_perm = Some(shaku_tap);
    r.card(db, "Metalworker")?.dyn_mana_perm = Some(metalworker_mana);
    let c = r.card(db, "Treasonous Ogre")?;
    c.extra_mana = Some(ogre_mana);
    c.on_tap_perm = Some(ogre_tap);
    r.card(db, "_____ Goblin")?.etb = Some(goblin_etb);
    let c = r.card(db, "Jeweled Amulet")?;
    c.options = Some(amulet_options);
    c.extra_mana = Some(amulet_mana);
    c.on_tap_perm = Some(amulet_tap);
    let c = r.card(db, "Grinding Station")?;
    c.etb = Some(station_etb);
    at_once(c, Event::Etb, false);
    r.card(db, "Monumental Henge")?.land_options = Some(henge_options);
    r.card(db, "Apple of Eden, Isu Relic")?.options = Some(apple_options);
    let c = r.card(db, "Rite of Flame")?;
    c.resolve = Some(rite_of_flame);
    c.prio = Some(zero_prio);
    Ok(())
}
