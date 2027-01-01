//! Practice mode: activated abilities of the Ur-Dragon, Kefka, Sauron and Thanos decks that the AI uses through its own
//! `options` hooks (which stay silent for a person, or only speak when the AI's value conditions say so). For a person
//! each is listed whenever the rules allow the activation, checked for timing, tapping and mana, then carried out,
//! asking the person what the card lets them choose (rust/agents/practice-gaps.md, Agent A).
//!
//! - **Garth One-Eye**: {T}; the name is chosen as the ability resolves (any of the six not yet chosen), then the copy's
//!   target (Terror, Disenchant) or X (Braingeyser) is chosen and the copy is cast from the pool. A copy the pool can't
//!   pay for ceases to exist, as the rules have it (the name is used up).
//! - **Kefka, Court Mage**: {8}, sorcery speed (`mine::kefka_ruin_go`; a person opponent picks what to sacrifice).
//! - **Nicol Bolas, the Ravager**: {4}{U}{B}{R}, sorcery speed (`card_models::bolas_flip`).
//! - **Thanos, the Mad Titan**: the power-up; odd or even is chosen as it resolves (`t6_thanos::thanos_go`).
//! - **Scion of the Ur-Dragon**: {2}; the person searches for the Dragon permanent card as the ability resolves.
//! - **Dragon's Hoard**, **Faerie Mastermind**, **Ranger-Captain of Eos**.
//! - **Quicksilver Amulet** (Karn, Legacy Reforged): {4}, {T}, at instant speed; the creature is chosen as the ability
//!   resolves, and may be none (`karn_cards::amulet_put`).
//!
//! Never reached for an AI seat: `cards::abilities` is only asked for a person's permanent.

use super::abilities::{PermAbility, Why, ability};
use super::{Target, choices, legal, mana};
use crate::engine::mana::cost_of;
use crate::engine::stack;
use crate::engine::zones;
use crate::flow::Res;
use crate::ids::{PermId, PlayerId};
use crate::impls::{card_models, garth, mine, t6_scion, t6_thanos, t45_urdragon};
use crate::state::{DataKey, Game, Val};

const KEFKA: &str = "Kefka, Court Mage // Kefka, Ruler of Ruin";

fn pname(g: &Game, p: PlayerId) -> String {
    g.player(p).name.to_string()
}

fn live(g: &Game, m: PermId) -> bool {
    g.perm(m).on_bf && !g.perm(m).phased
}

fn tap_ok(g: &Game, m: PermId, creature: bool) -> Why {
    let x = g.perm(m);
    if x.tapped {
        return Some(format!("{} is tapped.", x.name));
    }
    if creature && crate::engine::combat::tap_sick(g, m) {
        return Some(format!("{} has summoning sickness (it came under your control this turn).", x.name));
    }
    None
}

fn pay(g: &mut Game, p: PlayerId, gn: u32, pips: &str, what: &str) -> Res<Why> {
    Ok(mana::pay_ability_from_pool(g, p, gn, pips)?.map(|why| format!("Can't activate {what}. {why}")))
}

fn sorcery(g: &Game, p: PlayerId, what: &str) -> Why {
    legal::sorcery_timing(g, p).map(|why| why.replace("do that", &format!("activate {what}")))
}

/// the abilities of p's permanent m named `nm` that this file provides, or None
pub fn abilities(g: &Game, p: PlayerId, m: PermId, nm: &str) -> Option<Vec<PermAbility>> {
    Some(match nm {
        "Koma, Cosmos Serpent" => vec![
            ability("Sacrifice another Serpent: tap target permanent", koma_tap),
            ability("Sacrifice another Serpent: Koma gains indestructible until end of turn", koma_shield),
        ],
        "Staff of Compleation" => vec![ability("{T}, pay 1 life: destroy target permanent you own", staff_destroy)],
        "Garth One-Eye" => vec![ability(
            "{T}: choose a card name (Disenchant, Braingeyser, Terror, Shivan Dragon, Regrowth, Black Lotus), create a copy and cast it",
            garth_person,
        )],
        KEFKA => {
            if g.perm(m).data.truthy(DataKey::Ruin) {
                vec![] // Kefka, Ruler of Ruin has no activated ability
            } else {
                vec![ability(
                    "{8}: each opponent sacrifices a permanent of their choice; transform Kefka (sorcery speed)",
                    kefka_ruin,
                )]
            }
        }
        "Nicol Bolas, the Ravager" => {
            let x = g.perm(m);
            if x.token || x.phys.is_some() {
                vec![] // a token or a copy has no front face to turn over
            } else {
                vec![ability("{4}{U}{B}{R}: exile him, return him transformed (sorcery speed)", bolas_flip)]
            }
        }
        card_models::ARISEN => arisen(),
        "Thanos, the Mad Titan" => {
            let (gn, pips) = t6_thanos::cost(g, m);
            vec![ability(
                format!(
                    "Power-up {}: two +1/+1 counters; choose odd or even; destroy each other creature of that mana value (once)",
                    mana::cost_text(gn, pips)
                ),
                thanos_power_up,
            )]
        }
        "Scion of the Ur-Dragon" => vec![ability(
            "{2}: search for a Dragon permanent card, put it into your graveyard; Scion becomes a copy of it until end of turn",
            scion_search,
        )],
        "Sneak Attack" => vec![ability(
            "{R}: put a creature card from your hand onto the battlefield (it gains haste; sacrifice it at the beginning of the next end step)",
            sneak_person,
        )],
        "Quicksilver Amulet" if g.perm(m).neutered => vec![], // it has lost its abilities (Tishana's Tidebinder)
        "Quicksilver Amulet" => {
            let n = crate::impls::t45_urza_yawgmoth::act_cost(g, p, m, 4, 0); // what is charged (Gadgeteer, Power Artifact)
            let note = crate::impls::power_artifact::label_note(g, p, m, 4, 0);
            vec![ability(
                format!("{{{n}}}, {{T}}: put a creature card from your hand onto the battlefield{note}"),
                amulet_person,
            )]
        }
        "Dragon's Hoard" => vec![ability("{T}, remove a gold counter: draw a card", hoard_draw)],
        "Faerie Mastermind" => vec![ability("{3}{U}: each player draws a card", mastermind_draw)],
        "Ranger-Captain of Eos" => {
            vec![ability("Sacrifice it: your opponents can't cast noncreature spells this turn", ranger_silence)]
        }
        _ => return None,
    })
}

/// the rule of an ability's one target permanent
fn one_perm(ok: impl Fn(&Game, PermId) -> bool + Send + Sync + 'static) -> crate::state::AimRule {
    crate::state::AimRule { ok: std::sync::Arc::new(ok), more: false, each: false, any: false, numbered: None }
}

// ------------------------------------------------------------------ Koma, Cosmos Serpent
/// the person's Serpent to sacrifice for Koma, sacrificed; false: cancelled
fn koma_cost(g: &mut Game, p: PlayerId, koma: PermId) -> Res<bool> {
    let cands = crate::impls::t45_chulane_kinnan::serpents(g, p, koma);
    let prompt = "Koma: sacrifice which other Serpent?";
    let Some(s) = super::cards::pick_perm(g, p, "choose", prompt, &cands, Some("cancel"))? else { return Ok(false) };
    crate::glog!(g, "    {} sacrifices {} (Koma)", pname(g, p), g.perm(s).name);
    zones::die(g, s, "sac")?;
    Ok(true)
}

fn koma_tap(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if crate::impls::t45_chulane_kinnan::serpents(g, p, m).is_empty() {
        return Ok(Some("There is no other Serpent to sacrifice.".into()));
    }
    let cols = crate::engine::values::colors_of(g, m);
    let cands = super::cards::any_target(g, p, cols, &|_| true);
    let prompt = "Koma: tap which permanent?";
    let Some(t) = super::cards::pick_perm(g, p, "target", prompt, &cands, Some("cancel"))? else { return Ok(None) };
    if !koma_cost(g, p, m)? {
        return Ok(None);
    }
    let what = format!("Koma taps {}", g.perm(t).name);
    let rule = one_perm(|_, _| true);
    stack::ability_run_at(g, p, Some(m), None, &what, None, &[Target::Perm(t)], rule, |g, now, _| {
        for &x in now {
            if let Target::Perm(x) = x {
                g.perm_mut(x).tapped = true;
                crate::glog!(g, "    Koma taps {}", g.perm(x).name);
            }
        }
        Ok(())
    })?;
    Ok(None)
}

fn koma_shield(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if crate::impls::t45_chulane_kinnan::serpents(g, p, m).is_empty() {
        return Ok(Some("There is no other Serpent to sacrifice.".into()));
    }
    if !koma_cost(g, p, m)? {
        return Ok(None);
    }
    stack::ability_run(g, p, Some(m), None, "Koma gains indestructible", Some(5.0), None, |g| {
        if g.perm(m).on_bf {
            crate::impls::partials::eot_kw(g, m, "indestructible");
            crate::glog!(g, "    Koma gains indestructible");
        }
        Ok(())
    })?;
    Ok(None)
}

// ------------------------------------------------------------------ Staff of Compleation
/// {T}, pay 1 life: destroy target permanent you own (one another player controls included)
fn staff_destroy(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false) {
        return Ok(Some(why));
    }
    if !crate::engine::mana::can_pay_life(g, p, 1) {
        return Ok(Some("You can't pay 1 life.".into()));
    }
    let cols = crate::engine::values::colors_of(g, m);
    let cands = super::cards::any_target(g, p, cols, &|n| g.perm(n).orig == p);
    let prompt = "Staff of Compleation: destroy which permanent you own?";
    let Some(t) = super::cards::pick_perm(g, p, "target", prompt, &cands, Some("cancel"))? else { return Ok(None) };
    g.perm_mut(m).tapped = true;
    crate::engine::life::lose_life(g, p, 1, Some(p), "pay", None)?;
    crate::glog!(g, "  {} activates Staff of Compleation", pname(g, p));
    let rule = one_perm(move |g, n| g.perm(n).orig == p);
    stack::ability_run_at(g, p, Some(m), None, "destroy", None, &[Target::Perm(t)], rule, |g, now, _| {
        for &x in now {
            if let Target::Perm(x) = x {
                zones::die(g, x, "destroy")?;
            }
        }
        Ok(())
    })?;
    crate::engine::life::check_state(g)?;
    Ok(None)
}

// ------------------------------------------------------------------ Garth One-Eye
/// {T}: the ability goes on the stack; as it resolves the person chooses a name that hasn't been chosen, a copy of
/// that card is created, and they may cast it, paying its costs from the pool (a target or X is chosen as it is cast)
fn garth_person(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if g.perm(m).owner != p {
        return Ok(Some("Garth One-Eye isn't yours.".into()));
    }
    if let Some(why) = tap_ok(g, m, true) {
        return Ok(Some(why));
    }
    if garth::unchosen(g, m).is_empty() {
        return Ok(Some("Every name has been chosen for this Garth One-Eye.".into()));
    }
    g.perm_mut(m).tapped = true;
    crate::glog!(g, "  {} activates {}", pname(g, p), g.perm(m).name);
    stack::ability_run(g, p, Some(m), None, "choose a name, create a copy of it and cast it", None, None, |g| {
        garth_resolve(g, p, m)
    })?;
    Ok(None)
}

/// Garth One-Eye's ability as it resolves (once for each Rings of Brighthearth / Peter Parker's Camera copy, then for
/// the ability itself): a name not chosen yet, its copy, and the cast
fn garth_resolve(g: &mut Game, p: PlayerId, m: PermId) -> Res {
    // the name, as the ability resolves
    let left = garth::unchosen(g, m);
    if left.is_empty() {
        return Ok(());
    }
    let labels: Vec<String> = left
        .iter()
        .map(|&i| {
            let Some(c) = g.db.id(garth::NAMES[i]) else { return garth::NAMES[i].to_string() };
            let (gn, pips) = cost_of(g, p, c).parts();
            let ok = legal::tap_way(g, p, c, gn, &pips, 0).is_some();
            format!(
                "{} {}{}",
                garth::NAMES[i],
                mana::cost_text(gn, &pips),
                if ok { "" } else { " (you can't pay for it now)" }
            )
        })
        .collect();
    let k = choices::choose_one(
        g,
        p,
        "choose",
        "Garth One-Eye: choose a card name (a copy of it is created; you may cast it, paying its costs)",
        &labels,
    )?;
    let i = left[k];
    let mask = g.perm(m).data.int(DataKey::Garth) | (1 << i);
    g.perm_mut(m).data.set(DataKey::Garth, Val::Int(mask));
    let name = garth::NAMES[i];
    crate::glog!(g, "  {} chooses {}: a copy of it", g.perm(m).name, name);
    let Some(c) = g.db.id(name) else { return Ok(()) };
    // "you may cast the copy": declined, the name stays used and the copy ceases to exist
    {
        let cost = cost_of(g, p, c);
        let labels = vec![format!("cast {name} ({})", mana::cost_text(cost.generic(), cost.pips()))];
        let prompt = format!("Garth One-Eye: cast the copy of {name}?");
        if choices::choose(g, p, "choose", &prompt, &labels, Some("don't cast it"), None)?.is_none() {
            crate::glog!(g, "    {name} is not cast: the copy ceases to exist");
            return Ok(());
        }
    }
    // the target or X of the copy, chosen as it is cast
    let mut target: Option<PermId> = None;
    let mut x = 0u32;
    if let Some(tgts) = legal::spell_targets(g, p, c) {
        let tgts: Vec<PermId> =
            tgts.into_iter().filter_map(|t| if let Target::Perm(q) = t { Some(q) } else { None }).collect();
        if tgts.is_empty() {
            crate::glog!(g, "    {name} has no legal target: the copy ceases to exist");
            return Ok(());
        }
        let labels: Vec<String> = tgts.iter().map(|&q| legal::describe_target(g, p, Target::Perm(q))).collect();
        let k =
            choices::choose_one(g, p, "target", &format!("{name} (Garth One-Eye's copy): choose a target"), &labels)?;
        target = Some(tgts[k]);
    }
    if name == "Braingeyser" {
        let (gn, pips) = cost_of(g, p, c).parts();
        // the most X the pool and the untapped sources can pay for this spell (tapped into the pool before the cast)
        let have = mana::available(g, p).saturating_sub(gn + pips.chars().count() as u32);
        let top = (1..=have).take_while(|&x| mana::can_tap_to_pay_for(g, p, c, gn + x, &pips)).count() as u32;
        if top > 0 {
            let xs = choices::amount_choices(top);
            let labels: Vec<String> = xs.iter().map(|x| format!("X = {x}")).collect();
            let k = choices::choose_one(
                g,
                p,
                "choose",
                "Braingeyser (Garth One-Eye's copy): choose X (paid from what is left of your pool and untapped sources)",
                &labels,
            )?;
            x = xs[k];
        }
    }
    // Braingeyser: "target player draws X cards" (the person may make an opponent draw out)
    let mut face: Option<PlayerId> = None;
    if name == "Braingeyser" {
        let ps = crate::engine::values::target_players(g, p, crate::cards::Colors::from_letters("U"));
        let labels: Vec<String> = ps.iter().map(|&q| legal::describe_target(g, p, Target::Player(q))).collect();
        let k = choices::choose_one(
            g,
            p,
            "target",
            "Braingeyser (Garth One-Eye's copy): which player draws X cards?",
            &labels,
        )?;
        face = Some(ps[k]);
    }
    {
        // the costs come out of the pool: tap what it lacks, as the person would at the table
        let (gn, pips) = legal::base_cost_with(g, p, c, x, ""); // X is in the total (601.2f)
        let left = legal::tap_way(g, p, c, gn, &pips, 0).unwrap_or_else(|| pips.clone());
        let gn = crate::engine::mana::symbol_generic(g, p, c, gn, &pips, &left);
        let pips = left;
        if !mana::tap_to_pay_for(g, p, c, gn, &pips)? {
            return Ok(());
        }
    }
    if !garth::cast_copy_at(g, p, c, target, face, x)? {
        crate::glog!(
            g,
            "    {name} can't be cast (the mana isn't there, or it has no target): the copy ceases to exist"
        );
    }
    crate::engine::life::check_state(g)?;
    Ok(())
}

// ------------------------------------------------------------------ Kefka, Court Mage
fn kefka_ruin(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if g.perm(m).data.truthy(DataKey::Ruin) {
        return Ok(Some("Kefka has already transformed.".into()));
    }
    if let Some(why) = sorcery(g, p, "Kefka") {
        return Ok(Some(why));
    }
    if let Some(why) = mana::cost_problem(g, p, 8, "") {
        return Ok(Some(format!("Can't activate Kefka. {why}")));
    }
    if !mine::kefka_ruin_go(g, m, p, 0)? {
        return Ok(Some("Can't activate Kefka now.".into()));
    }
    crate::engine::life::check_state(g)?;
    Ok(None)
}

// ------------------------------------------------------------------ Nicol Bolas, the Ravager
fn bolas_flip(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = sorcery(g, p, "Nicol Bolas") {
        return Ok(Some(why));
    }
    if let Some(why) = mana::ability_cost_problem(g, p, 4, "UBR") {
        return Ok(Some(format!("Can't activate Nicol Bolas. {why}")));
    }
    if !card_models::bolas_flip(g, m, p, 0)? {
        return Ok(Some("Can't activate Nicol Bolas now.".into()));
    }
    crate::engine::life::check_state(g)?;
    Ok(None)
}

// ------------------------------------------------------------------ Thanos, the Mad Titan
fn thanos_power_up(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if t6_thanos::used(g, m) {
        return Ok(Some("Thanos has already powered up (each power-up ability may be activated only once).".into()));
    }
    let (gn, pips) = t6_thanos::cost(g, m);
    if let Some(why) = mana::ability_cost_problem(g, p, gn, pips) {
        return Ok(Some(format!("Can't activate Thanos' power-up. {why}")));
    }
    if !t6_thanos::thanos_go(g, m, p, 0)? {
        return Ok(Some("Can't activate Thanos' power-up now.".into()));
    }
    Ok(None)
}

// ------------------------------------------------------------------ Scion of the Ur-Dragon
fn scion_search(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if t6_scion::is_copy(g, m) {
        return Ok(Some(
            "Scion of the Ur-Dragon is a copy of another card and has lost this ability for the turn.".into(),
        ));
    }
    if let Some(why) = pay(g, p, 2, "", "Scion of the Ur-Dragon")? {
        return Ok(Some(why));
    }
    crate::glog!(g, "  {} activates Scion of the Ur-Dragon", pname(g, p));
    stack::ability_run(g, p, Some(m), None, "search for a Dragon, become a copy of it", None, None, |g| {
        if g.over {
            return Ok(());
        }
        // the search, as the ability resolves
        let found = choices::search(
            g,
            p,
            &|g: &Game, c| {
                let d = g.db.get(c);
                d.perm && t45_urdragon::dragon_card(g, c)
            },
            1,
            "Scion of the Ur-Dragon: search your library for a Dragon permanent card (it goes to your graveyard)",
            true,
        )?;
        if let Some(&c) = found.first() {
            g.player_mut(p).gy.push(c);
            crate::glog!(g, "    {} puts {} into the graveyard", pname(g, p), g.db.get(c).name);
            if live(g, m) {
                t6_scion::become_copy(g, m, c);
            }
        }
        Ok(())
    })?;
    Ok(None)
}

// ------------------------------------------------------------------ Dragon's Hoard
fn hoard_draw(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = tap_ok(g, m, false) {
        return Ok(Some(why));
    }
    if t45_urdragon::gold(g, m) <= 0 {
        return Ok(Some("Dragon's Hoard has no gold counter to remove.".into()));
    }
    if !t45_urdragon::hoard_go(g, m, p, 0)? {
        return Ok(Some("Can't activate Dragon's Hoard now.".into()));
    }
    crate::engine::life::check_state(g)?;
    Ok(None)
}

// ------------------------------------------------------------------ Faerie Mastermind
fn mastermind_draw(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = pay(g, p, 3, "U", "Faerie Mastermind")? {
        return Ok(Some(why));
    }
    crate::glog!(g, "  {} activates Faerie Mastermind: each player draws a card", pname(g, p));
    stack::ability_run(g, p, Some(m), None, "each player draws a card", None, None, |g| {
        let first = g.active.unwrap_or(p);
        let order: Vec<PlayerId> = std::iter::once(first).chain(g.after(first)).collect();
        for q in order {
            if g.player(q).alive && !g.over {
                zones::draw(g, q, 1, false)?;
            }
        }
        crate::engine::life::check_state(g)
    })?;
    Ok(None)
}

// ------------------------------------------------------------------ Ranger-Captain of Eos
fn ranger_silence(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if !live(g, m) {
        return Ok(Some("Ranger-Captain of Eos isn't on the battlefield.".into()));
    }
    let cd = g.perm(m).card();
    zones::die(g, m, "sac")?;
    crate::glog!(
        g,
        "  {} sacrifices Ranger-Captain of Eos: opponents can't cast noncreature spells this turn",
        pname(g, p)
    );
    stack::ability_run(
        g,
        p,
        None,
        Some(cd),
        "your opponents can't cast noncreature spells this turn",
        None,
        None,
        |g| {
            g.silence = Some((g.turn_stamp(), p));
            g.locks_used = true; // `castable` must ask from now on (`Game::cast_checks`)
            Ok(())
        },
    )?;
    Ok(None)
}

// ------------------------------------------------------------------ spells whose effect the engine has no code for
/// A person's instant or sorcery of these decks that the engine resolves only through the AI's protection code (the
/// AI casts it as a response in `ai::pool`, never through `cast_card`): Slip Out the Back. True if handled here.
pub fn resolve_spell(g: &mut Game, _p: PlayerId, c: crate::ids::CardId, ctx: &crate::state::Ctx) -> Res<bool> {
    match &*g.db.get(c).name {
        "Slip Out the Back" => {
            // put a +1/+1 counter on target creature; it phases out (and so does anything attached to it)
            if let Some(t) = ctx.target.filter(|&t| live(g, t)) {
                crate::engine::repl::put_plus(g, t, 1);
                let worn: Vec<PermId> = g
                    .players
                    .iter()
                    .flat_map(|q| q.perms.iter().copied())
                    .filter(|&x| g.perm(x).attached == Some(t))
                    .collect();
                for x in worn.into_iter().chain([t]) {
                    g.perm_mut(x).phased = true;
                }
                if !g.control_links.is_empty() {
                    crate::engine::control::end_links(g);
                }
                crate::glog!(g, "    {}: {} gets a +1/+1 counter and phases out", g.db.get(c).name, g.perm(t).name);
            }
            Ok(true)
        }
        _ => Ok(false),
    }
}

// ------------------------------------------------------------------ Nicol Bolas, the Arisen
/// The back face Bolas turns into: a 7-loyalty planeswalker whose abilities are compiled (`dsl::use_loyalty` carries
/// them out, asking the person for the targets). Without these the person could flip Bolas and never use the walker.
fn arisen() -> Vec<PermAbility> {
    let list: [(u16, i32, &str); 4] = [
        (0, 2, "draw two cards"),
        (1, -3, "Nicol Bolas deals 10 damage to target creature or planeswalker"),
        (2, -4, "put target creature or planeswalker card from a graveyard onto the battlefield under your control"),
        (3, -12, "exile all but the bottom card of target player's library"),
    ];
    list.into_iter()
        .map(|(idx, cost, text)| {
            ability(format!("{cost:+}: {text}"), move |g: &mut Game, p: PlayerId, m: PermId| {
                if let Some(why) = legal::sorcery_timing(g, p) {
                    return Ok(Some(why.replace("do that", "activate a loyalty ability")));
                }
                if !mine::pw_once(g, m) {
                    return Ok(Some(format!("{} has already used a loyalty ability this turn.", g.perm(m).name)));
                }
                let have = g.perm(m).loyalty.unwrap_or(0);
                if cost < 0 && have < -cost {
                    return Ok(Some(format!("{} has only {have} loyalty.", g.perm(m).name)));
                }
                if !crate::dsl::use_loyalty(g, p, m, idx)? {
                    return Ok(Some("Can't activate that now.".into()));
                }
                crate::engine::life::check_state(g)?;
                Ok(None)
            })
        })
        .collect()
}

fn sneak_person(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if let Some(why) = pay(g, p, 0, "R", "Sneak Attack")? {
        return Ok(Some(why));
    }
    crate::glog!(g, "  {} activates Sneak Attack", pname(g, p));
    stack::ability_run(
        g,
        p,
        Some(m),
        None,
        "put a creature card from your hand onto the battlefield",
        None,
        None,
        |g| {
            let cs: Vec<_> = g.player(p).hand.iter().copied().filter(|&c| g.db.get(c).creature).collect();
            let labels: Vec<_> = cs.iter().map(|&c| g.db.get(c).name.to_string()).collect();
            if let Some(i) = choices::choose(
                g,
                p,
                "choose",
                "Sneak Attack: put which creature card from your hand onto the battlefield?",
                &labels,
                Some("none"),
                None,
            )? {
                mine::sneak_put(g, p, cs[i])?;
            }
            Ok(())
        },
    )?;
    Ok(None)
}

/// Quicksilver Amulet: "{4}, {T}: You may put a creature card from your hand onto the battlefield." Any time the person
/// has priority (the {4} is less with a Power Artifact on it or a Forensic Gadgeteer: `act_cost`). Refused while it is
/// tapped, with too little in the pool or with no creature card in hand; the
/// creature is chosen as the ability resolves, and the person may choose none.
fn amulet_person(g: &mut Game, p: PlayerId, m: PermId) -> Res<Why> {
    if g.perm(m).neutered {
        return Ok(Some("Quicksilver Amulet has lost its abilities.".into()));
    }
    // `creature: true`: an Amulet animated this turn (Karn, the Great Creator) is summoning sick and cannot pay {T}
    if let Some(why) = tap_ok(g, m, true) {
        return Ok(Some(why));
    }
    if !crate::engine::values::hand_proper(g, p).iter().any(|&c| g.db.get(c).creature) {
        return Ok(Some("You have no creature card in your hand.".into()));
    }
    let cost = crate::impls::t45_urza_yawgmoth::act_cost(g, p, m, 4, 0);
    if let Some(why) = pay(g, p, cost, "", "Quicksilver Amulet")? {
        return Ok(Some(why));
    }
    g.perm_mut(m).tapped = true; // the cost
    crate::glog!(g, "  {} activates Quicksilver Amulet", pname(g, p));
    stack::ability_run(
        g,
        p,
        Some(m),
        None,
        "put a creature card from your hand onto the battlefield",
        None,
        None,
        |g| {
            let hand = crate::engine::values::hand_proper(g, p);
            let cs: Vec<_> = hand.into_iter().filter(|&c| g.db.get(c).creature).collect();
            let labels: Vec<_> = cs.iter().map(|&c| g.db.get(c).name.to_string()).collect();
            if let Some(i) = choices::choose(
                g,
                p,
                "choose",
                "Quicksilver Amulet: put which creature card from your hand onto the battlefield?",
                &labels,
                Some("none"),
                None,
            )? {
                crate::impls::karn_cards::amulet_put(g, p, cs[i])?;
            }
            Ok(())
        },
    )?;
    Ok(None)
}
