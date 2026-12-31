//! The cloud deck (decklists/pool/retired/cloud-midgar-equipment.md): mono-white Equipment around Cloud, Midgar Mercenary. Its
//! card code and AI plan. The brief is rust/agents/archive/cloud-core.md; the verdicts are in data/card_overrides.toml.
//!
//! What lives here:
//! - **Cloud's trigger doubling**: `doubles`, asked by `stack::queue_triggers` for every trigger it queues. While Cloud
//!   is equipped, a trigger whose source is Cloud, or an Equipment attached to him, goes on the queue twice. (An
//!   Equipment's "equipped creature has 'whenever this creature attacks ...'" is queued with the Equipment as its
//!   source, so it counts as long as the Equipment is on Cloud.)
//! - **Attaching**: `attach` (free, no cost), `equip_cost` (the equip cost of an Equipment for one creature: Wrecking
//!   Ball Arm for a legend {3}, Hulkbuster Armor for a Hero {3}, Veteran's Powerblade for a Soldier {W}, Puresteel
//!   Paladin's metalcraft {0}, Helitrooper -{2}), read by `dsl::equip_options`.
//! - The Equipment and the creatures of the brief (see `register`), the evasion rules (`evasion_blocked`: Wrecking Ball
//!   Arm, Trailblazer's Boots, Magitek Scythe's "must be blocked" in `must_be_blocked`) and Cloud's search order
//!   (`cloud_pick`: the card's own choice, also read by `reenter_value`).
//!
//! The deck's own AI (cast priorities, protection and wipe answers, equip weights, attack and keep rules, the
//! look-ahead bonuses) was deleted on 2026-11-01: it plays the generic policy and `data/plans/cloud.toml`
//! (`documents/audit/phase4/hand-off-design.md`, "Deleted, part 2").

use crate::cards::{CardDb, Types};
use crate::engine::mana::{can_pay, can_pay_price, can_pay_spell, pay, pay_price, pay_spell};
use crate::engine::repl;
use crate::engine::stack::{ability_window, may_window, may_window_card, trigger_window};
use crate::engine::values::{colors_of, epow, etgh, has_type, protected_from, pval};
use crate::engine::zones::{Enter, Tokens, draw, enter, make_tokens, max_by};
use crate::flow::Res;
use crate::hooks::{Action, Opt, Registry, Sacrificed, Src};
use crate::ids::{CardId, PermId, PlayerId};
use crate::satsum::SatSum;
use crate::state::Game;
use crate::sym::intern;

pub const CLOUD: &str = "Cloud, Midgar Mercenary";
const CLOGGED_HAND: usize = 7;
const KEY: &str = "cloud";

/// The Swords the list doesn't run, in the order Cloud's search takes them after Fire and Ice, Hearth and Home and
/// Feast and Famine: War and Peace (its hand damage is doubled), Forge and Frontier (cards and a land), Truth and Justice
/// (counters, proliferate), Light and Shadow, Sinew and Steel, Once and Future (few cheap instants here), Body and Mind
const MORE_SWORDS: [&str; 7] = [
    "Sword of War and Peace",
    "Sword of Forge and Frontier",
    "Sword of Truth and Justice",
    "Sword of Light and Shadow",
    "Sword of Sinew and Steel",
    "Sword of Once and Future",
    "Sword of Body and Mind",
];

// ------------------------------------------------------------------ small helpers
fn live(g: &Game, m: PermId) -> bool {
    let x = g.perm(m);
    x.on_bf && !x.phased
}

fn name_of(g: &Game, m: PermId) -> &str {
    g.perm(m).cd.map_or("", |c| &g.db.get(c).name)
}

fn card_name(g: &Game, c: CardId) -> &str {
    &g.db.get(c).name
}

fn owner(g: &Game, m: PermId) -> PlayerId {
    g.perm(m).owner
}

/// m is an Equipment permanent
pub fn is_equipment(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| g.db.get(c).has_subtype("equipment"))
}

fn is_equipment_card(g: &Game, c: CardId) -> bool {
    g.db.get(c).has_subtype("equipment")
}

fn is_artifact(g: &Game, m: PermId) -> bool {
    g.perm(m).cd.is_some_and(|c| g.db.get(c).types.has(Types::ARTIFACT))
}

/// the Equipment attached to m (all of its controller's)
pub fn equipment_on(g: &Game, m: PermId) -> Vec<PermId> {
    g.player(owner(g, m))
        .perms
        .iter()
        .copied()
        .filter(|&e| g.perm(e).attached == Some(m) && g.perm(e).on_bf && is_equipment(g, e))
        .collect()
}

/// p's Equipment on the battlefield
pub fn my_equipment(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&e| live(g, e) && is_equipment(g, e)).collect()
}

/// p's Cloud, if he is out
pub fn cloud_of(g: &Game, p: PlayerId) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| live(g, m) && name_of(g, m) == CLOUD)
}

/// p's creature named `name`, if out
fn creature_named(g: &Game, p: PlayerId, name: &str) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| live(g, m) && name_of(g, m) == name)
}

fn in_hand(g: &Game, p: PlayerId, name: &str) -> bool {
    g.player(p).hand.iter().any(|&c| card_name(g, c) == name)
}

// ------------------------------------------------------------------ Cloud: the trigger doubling
/// the Cloud whose doubling applies to a trigger sourced by `s` (Cloud himself, or an Equipment attached to him),
/// when he is equipped
fn doubling_cloud(g: &Game, s: PermId) -> Option<PermId> {
    let x = g.perm(s);
    let cd = x.cd?;
    let cloud = if &*g.db.get(cd).name == CLOUD {
        s
    } else if let Some(t) = x.attached
        && g.perm(t).on_bf
        && g.db.get(cd).has_subtype("equipment")
        && g.perm(t).cd.is_some_and(|c| &*g.db.get(c).name == CLOUD)
    {
        t
    } else {
        return None;
    };
    (g.perm(cloud).on_bf && !g.perm(cloud).phased && !g.perm(cloud).neutered && !equipment_on(g, cloud).is_empty())
        .then_some(cloud)
}

/// a trigger of `s` triggers an additional time (Cloud, Midgar Mercenary): asked by `stack::queue_triggers`
pub fn doubles(g: &Game, s: PermId) -> bool {
    doubling_cloud(g, s).is_some()
}

// ------------------------------------------------------------------ attaching
/// attach Equipment e to creature m, free: both must be out and under the same control
pub fn attach(g: &mut Game, e: PermId, m: PermId) -> bool {
    if !live(g, e) || !live(g, m) || !g.is_creature(m) || owner(g, e) != owner(g, m) || e == m {
        return false;
    }
    if g.perm(e).attached == Some(m) {
        return true;
    }
    crate::glog!(g, "    {} attaches to {}", g.perm(e).name, g.perm(m).name);
    g.perm_mut(e).attached = Some(m);
    crate::engine::chars::ability_timestamp(g, e);
    true
}

/// how good a creature is as the one wearing p's Equipment: Cloud above all, then size, evasion and being ready
pub fn holder_score(g: &Game, m: PermId) -> f64 {
    let x = g.perm(m);
    let mut s = 0.3 * epow(g, m) as f64 + 0.1 * etgh(g, m) as f64;
    if name_of(g, m) == CLOUD {
        s += 50.0;
    }
    if x.fly || crate::dsl::has_kw(g, m, "flying") {
        s += 2.0;
    }
    if matches!(name_of(g, m), "Balan, Wandering Knight" | "Kor Duelist") {
        s += 3.0; // double strike when equipped: the backup carriers while Cloud is away
    }
    if x.sick {
        s -= 1.0;
    }
    if x.noatk || !g.is_creature(m) {
        s -= 100.0;
    }
    s
}

/// p's best creature to wear Equipment
pub fn best_holder(g: &Game, p: PlayerId) -> Option<PermId> {
    let cs: Vec<PermId> =
        g.player(p).perms.iter().copied().filter(|&m| live(g, m) && g.is_creature(m) && !g.perm(m).noatk).collect();
    max_by(&cs, |m| holder_score(g, m))
}

/// `best_holder` for a targeted ability of a source of these colours (Kor Outfitter, Ardenn: white): a creature with
/// protection from them is no target. Equip abilities come from colourless Equipment and use `best_holder`.
pub fn best_holder_from(g: &Game, p: PlayerId, source: crate::cards::Colors) -> Option<PermId> {
    let cs: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| live(g, m) && g.is_creature(m) && !g.perm(m).noatk && !protected_from(g, m, source))
        .collect();
    max_by(&cs, |m| holder_score(g, m))
}

fn metalcraft(g: &Game, p: PlayerId) -> bool {
    // three or more artifacts: the Treasure, Food, Clue and Blood tokens (counters on the player) are artifacts too
    let pl = g.player(p);
    let tokens = (pl.treasures + pl.foods + pl.clues + pl.bloods) as usize;
    pl.perms.iter().filter(|&&m| live(g, m) && is_artifact(g, m)).count() + tokens >= 3
}

/// the equip cost of Equipment e (printed `base`) onto creature m, with the cards that change it; {0} for the first
/// equip p activates on their turn with Forge Anew out
pub fn equip_cost(g: &Game, p: PlayerId, e: PermId, m: PermId, base: u32) -> u32 {
    if forge_free(g, p) { 0 } else { equip_cost_full(g, p, e, m, base) }
}

/// `equip_cost` without Forge Anew
pub fn equip_cost_full(g: &Game, p: PlayerId, e: PermId, m: PermId, base: u32) -> u32 {
    let mut n = base;
    match name_of(g, e) {
        "Wrecking Ball Arm" if crate::cardcode::is_legendary(g, m) => n = n.min(3), // Equip legendary creature {3}
        "Hulkbuster Armor" if has_type(g, m, "hero") => n = n.min(3),               // Equip Hero {3}
        "Veteran's Powerblade" if has_type(g, m, "soldier") => n = n.min(1),        // Equip Soldier {W}
        _ => {}
    }
    if metalcraft(g, p) && creature_named(g, p, "Puresteel Paladin").is_some() {
        n = 0; // Puresteel Paladin: equip {0} with three or more artifacts
    }
    if name_of(g, m) == "Helitrooper" {
        n = n.saturating_sub(2); // Equip abilities that target Helitrooper cost {2} less
    }
    n = n.saturating_sub(crate::impls::t3_aurelia::equip_discount(g, p)); // Fighter Class, level 2
    // Auriok Steelshaper: equip costs you pay cost {1} less each (generic only: Veteran's Powerblade's {W} stays)
    let colored = name_of(g, e) == "Veteran's Powerblade" && has_type(g, m, "soldier");
    if !colored {
        let shapers = g.player(p).perms.iter().filter(|&&s| live(g, s) && name_of(g, s) == STEELSHAPER).count() as u32;
        n = n.saturating_sub(shapers);
        // Forensic Gadgeteer ({1} less) and a Power Artifact on the Equipment ({2} less): an artifact's activated abilities
        // (equip is one) cost less, together never under {1}
        n = crate::impls::t45_urza_yawgmoth::act_cost(g, p, e, n, 0);
    }
    n
}

// ------------------------------------------------------------------ evasion
/// can't-be-blocked rules of the Equipment of the deck: b can't block a (read by `cardcode::evasion_blocked`)
pub fn evasion_blocked(g: &Game, b: PermId, a: PermId) -> bool {
    let p = owner(g, a);
    for e in equipment_on(g, a) {
        match name_of(g, e) {
            // Equipped creature can't be blocked by creatures with power 2 or less
            "Wrecking Ball Arm" if epow(g, b) <= 2 => return true,
            // nonbasic landwalk: unblockable while the defending player controls a nonbasic land
            "Trailblazer's Boots" => {
                let d = owner(g, b);
                if d != p && g.player(d).lands.iter().any(|&l| g.perm(l).on_bf && !g.db.get(g.perm(l).card()).basic) {
                    return true;
                }
            }
            _ => {}
        }
    }
    false
}

/// the equipped creature loses flying (Colossus Hammer): `chars::loses_keyword`, from the table of named effects
pub fn loses_flying(g: &Game, m: PermId) -> bool {
    crate::engine::chars::loses_keyword(g, m, "flying")
}

/// attackers marked "must be blocked if able" (Magitek Scythe) get a blocker if any can block them: `ai_blocks` calls
/// this with the blocks it chose and adds the missing ones
pub fn must_be_blocked(g: &Game, a: PermId) -> bool {
    g.perm(a).eot_kw.contains(&"must be blocked")
}

/// an attacker that must be blocked if able (Magitek Scythe) gets the cheapest blocker that can block it, when the
/// blocks the AI chose left it alone
pub fn force_blocks(g: &Game, d: PlayerId, atk: &[PermId], unbl: &[PermId], assign: &mut Vec<(PermId, PermId)>) {
    for &a in atk {
        if !must_be_blocked(g, a) || unbl.contains(&a) || assign.iter().any(|x| x.0 == a) || !g.perm(a).on_bf {
            continue;
        }
        let cands: Vec<PermId> = g
            .player(d)
            .perms
            .iter()
            .copied()
            .filter(|&b| g.is_creature(b) && !g.perm(b).tapped && !g.perm(b).phased)
            .filter(|&b| !assign.iter().any(|x| x.1 == b) && crate::engine::combat::can_block(g, b, a))
            .collect();
        if let Some(b) = crate::engine::zones::min_by(&cands, |b| pval(g, b)) {
            assign.push((a, b));
        }
    }
}

// ------------------------------------------------------------------ Cloud, Midgar Mercenary: the search
/// the order the deck wants its Equipment found in, by need
fn cloud_pick(g: &Game, p: PlayerId) -> Option<CardId> {
    let lib: Vec<CardId> =
        crate::engine::zones::searchable(g, p).into_iter().filter(|&c| is_equipment_card(g, c)).collect();
    if lib.is_empty() {
        return None;
    }
    let out = |n: &str| {
        creature_named(g, p, n).is_some() || g.player(p).perms.iter().any(|&m| live(g, m) && name_of(g, m) == n)
    };
    let have = |n: &str| out(n) || in_hand(g, p, n);
    let first = |ns: &[&str]| -> Option<CardId> {
        ns.iter().filter(|n| !have(n)).filter_map(|n| g.db.id(n)).find(|c| lib.contains(c))
    };
    let held = my_equipment(g, p).len() + g.player(p).hand.iter().filter(|&&c| is_equipment_card(g, c)).count();
    let kaldra = ["Sword of Kaldra", "Shield of Kaldra", "Helm of Kaldra"];
    let kaldra_out = kaldra.iter().filter(|n| have(n)).count();
    if kaldra_out == 2 {
        // the two other Kaldra pieces out: the third
        if let Some(c) = first(&kaldra) {
            return Some(c);
        }
    }
    if let Some(cl) = cloud_of(g, p)
        && !equipment_on(g, cl).iter().any(|&e| name_of(g, e) == "Shield of Kaldra")
        && crate::ai::brain::removal_risk(g, p) >= 0.35
        && let Some(c) = first(&["Shield of Kaldra"])
    {
        return Some(c); // Cloud is threatened
    }
    // mana the next turn can spend: the lands out, a land drop, the mana rocks
    let rocks = g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| live(g, m) && g.perm(m).cd.is_some_and(|c| g.db.get(c).tag(crate::tag::Tag::Rock)))
        .count();
    let mana = g.player(p).lands.iter().filter(|&&l| g.perm(l).on_bf).count() as u32 + 1 + rocks as u32;
    let (free_equips, shapers) = equip_engine(g, p);
    // cast + equip cost of a card (Cid is in the cast cost; free-equip engines and Steelshapers lower the equip cost)
    let total = |c: CardId| -> u32 {
        let cast = crate::engine::mana::cost_of(g, p, c).0;
        let d = g.db.get(c);
        let eq = d
            .abilities
            .iter()
            .find_map(|a| match a {
                crate::dsl::model::Ability::Static { kind, mana, .. } if kind == "equip_cost" => {
                    Some(mana.unwrap_or(2))
                }
                _ => None,
            })
            .unwrap_or(match &*d.name {
                "Champion's Helm" => 1,
                _ => 2, // Sword of Feast and Famine
            });
        cast + if free_equips { 0 } else { eq.saturating_sub(shapers) }
    };
    if free_equips {
        // equips are (nearly) free: the biggest payoff the mana can cast
        let big = ["Sword of Kaldra", "Helm of Kaldra", "Shield of Kaldra", "Wrecking Ball Arm", "Colossus Hammer"];
        let cast = |c: CardId| cast_cost(g, p, c);
        if let Some(c) =
            big.iter().filter(|n| !have(n)).filter_map(|n| g.db.id(n)).find(|c| lib.contains(c) && cast(*c) <= mana)
        {
            return Some(c);
        }
    }
    let exposed = crate::ai::brain::removal_risk(g, p) >= 0.3;
    // Sword of Feast and Famine untaps the lands (the mana to equip or cast the next piece) and its discard is cheap
    // with a clogged hand; it also brings a different protection pair, so it comes before Hearth and Home once a Sword
    // is already out or held, and first of all with a truly clogged hand (7+ cards)
    let sword_held = ["Sword of Fire and Ice", "Sword of Hearth and Home"].iter().chain(&MORE_SWORDS).any(|n| have(n));
    let clogged = g.player(p).hand.len() >= CLOGGED_HAND; // a typical turn-2 hand is 5-6 cards: not clogged
    let mut order: Vec<&str> = if clogged {
        vec!["Sword of Feast and Famine", "Sword of Fire and Ice", "Sword of Hearth and Home"]
    } else if sword_held {
        vec!["Sword of Fire and Ice", "Sword of Feast and Famine", "Sword of Hearth and Home"]
    } else {
        vec!["Sword of Fire and Ice", "Sword of Hearth and Home", "Sword of Feast and Famine"]
    };
    order.extend(MORE_SWORDS); // the other Swords, after the deck's three (none is in the list today)
    if exposed && held >= 1 {
        order.insert(0, "Champion's Helm"); // hexproof for the legend
    } else {
        order.push("Champion's Helm");
    }
    if held == 0 {
        order.extend(["Wrecking Ball Arm", "Hero's Blade", "Sword of Kaldra", "Mask of Memory"]);
    } else {
        order.extend(["Mask of Memory", "Sword of Kaldra", "Wrecking Ball Arm", "Hero's Blade"]);
    }
    order.extend(["Colossus Hammer", "Hulkbuster Armor", "Shield of Kaldra", "Helm of Kaldra"]);
    // the first piece that can be cast next turn and equipped within a turn after (cast + equip <= mana + 2), in order
    let ready =
        order.iter().filter(|n| !have(n)).filter_map(|n| g.db.id(n)).find(|c| lib.contains(c) && total(*c) <= mana + 2);
    if let Some(c) = ready {
        return Some(c);
    }
    const REST: [&str; 14] = [
        "Conformer Shuriken",
        "Medic's Kitesail",
        "Magitek Scythe",
        "White Mage's Staff",
        "Veteran's Powerblade",
        "Explorer's Scope",
        "Trailblazer's Boots",
        "Squire's Lightblade",
        "Nim Deathmantle",
        "Hero's Heirloom",
        "Hulkbuster Armor",
        "Wrecking Ball Arm",
        "Sword of Kaldra",
        "Mask of Memory",
    ];
    if let Some(c) =
        REST.iter().filter(|n| !have(n)).filter_map(|n| g.db.id(n)).find(|c| lib.contains(c) && total(*c) <= mana + 2)
    {
        return Some(c);
    }
    // nothing fits: the cheapest piece to cast and equip
    let mut left: Vec<CardId> = lib.iter().copied().filter(|&c| !have(card_name(g, c))).collect();
    left.sort_by_key(|&c| total(c));
    left.first().copied()
}

/// When Cloud enters, search your library for an Equipment card, reveal it, put it into your hand, then shuffle.
fn cloud_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if !trigger_window(g, o, Some(src), "search for an Equipment", Some(7.0))? {
        return Ok(());
    }
    let pick = if crate::human::is_human(g, o) { None } else { cloud_pick(g, o) };
    let human = crate::human::is_human(g, o);
    super::t1::tutor_named(g, o, &|g, c| is_equipment_card(g, c) && (human || Some(c) == pick), 1, "hand", CLOUD)?;
    Ok(())
}

// ------------------------------------------------------------------ Hero's Blade, Armory Automaton, Beatrix
/// Hero's Blade: whenever a legendary creature you control enters, you may attach it to that creature
fn blade_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if m == src || owner(g, m) != o || !live(g, src) || !live(g, m) || !g.is_creature(m) {
        return Ok(());
    }
    if !crate::cardcode::is_legendary(g, m) {
        return Ok(());
    }
    // worth it when the Blade is loose, or the new legend is the better one to wear it
    let better = match g.perm(src).attached.filter(|&t| live(g, t)) {
        None => true,
        Some(t) => t != m && holder_score(g, m) > holder_score(g, t) + 1.0,
    };
    if (better || crate::human::is_human(g, o))
        && may_window(g, o, Some(src), "attach to the legendary creature", Some(6.0))?
    {
        attach(g, src, m);
    }
    Ok(())
}

/// Equipment worth taking onto `to`: loose, or on a creature that is a worse holder
pub(crate) fn pullable(g: &Game, p: PlayerId, to: PermId) -> Vec<PermId> {
    my_equipment(g, p)
        .into_iter()
        .filter(|&e| match g.perm(e).attached.filter(|&t| live(g, t)) {
            None => true,
            Some(t) => t != to && holder_score(g, to) > holder_score(g, t) + 1.0,
        })
        .collect()
}

/// Armory Automaton: whenever it enters or attacks, you may attach any number of target Equipment to it
fn armory_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    armory_attach(g, src)
}

fn armory_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if owner(g, src) == p && atk.contains(&src) {
        armory_attach(g, src)?;
    }
    Ok(vec![])
}

fn armory_attach(g: &mut Game, src: PermId) -> Res {
    let o = owner(g, src);
    let es: Vec<PermId> = pullable(g, o, src).into_iter().filter(|&e| g.perm(e).attached != Some(src)).collect();
    if es.is_empty() || !may_window(g, o, Some(src), "attach Equipment to itself", Some(5.0))? {
        return Ok(());
    }
    for e in es {
        attach(g, e, src);
    }
    Ok(())
}

/// Beatrix: at the beginning of combat on your turn, you may attach any number of Equipment you control to target
/// creature you control (the best holder)
fn beatrix_combat(g: &mut Game, src: Src, p: PlayerId) -> Res<Vec<PermId>> {
    if owner(g, src) != p || !live(g, src) {
        return Ok(vec![]);
    }
    let Some(to) = best_holder(g, p) else { return Ok(vec![]) };
    let es = pullable(g, p, to);
    if es.is_empty() || !may_window(g, p, Some(src), "attach Equipment", Some(5.0))? {
        return Ok(vec![]);
    }
    for e in es {
        attach(g, e, to);
    }
    Ok(vec![])
}

// ------------------------------------------------------------------ Kor Outfitter, Brass Squire, Auriok Steelshaper
const STEELSHAPER: &str = "Auriok Steelshaper";

/// the yoshimaru seat's free attach (Kor Outfitter, Ardenn), under the guide-backed carrier rule: the creature that
/// wears the Equipment it can pull, and that Equipment (best first: highest `tymna_cards::equip_holder_value`, a loose
/// piece before a worn one on a tie). Each (Equipment, creature) pair is scored with `equip_holder_value`, which is
/// only the rule (the veto and Tymna's no-power rule), so the values are 0 and `holder_score` picks the creature. A
/// pair the rule is against (`holder_penalised`: protection from white on Walking Ballista, +power Equipment on Tymna)
/// is dropped, and so is a worn piece unless the new holder scores strictly higher than its current one, so a worn
/// piece moves only off a penalised holder. A creature scores `holder_score` plus (value + 2) for each kept piece: all
/// of them with `single = false` (Ardenn moves every piece to one target, so the creature that can wear the most
/// wins), the best one with `single = true` (Kor Outfitter attaches one). Loose Swiftfoot Boots are never kept while
/// Tymna is another legal target. Nothing is returned when no creature keeps a piece.
pub(crate) fn yoshimaru_attach(
    g: &Game,
    p: PlayerId,
    source: crate::cards::Colors,
    single: bool,
) -> Option<(PermId, Vec<PermId>)> {
    use super::tymna_cards::{equip_holder_value as value, holder_penalised};
    let cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| live(g, m) && g.is_creature(m) && !g.perm(m).noatk && !protected_from(g, m, source))
        .collect();
    let mut best: Option<(PermId, Vec<PermId>, f64)> = None;
    for &to in &cands {
        let mut kept: Vec<(PermId, f64, bool)> = pullable(g, p, to)
            .into_iter()
            .filter(|&e| g.perm(e).attached != Some(to) && !holder_penalised(g, e, to))
            // loose Swiftfoot Boots stay loose for Tymna's {1} equip (`pool::special_options` equips only unattached
            // Boots, and nothing pulls them back off a better-scoring creature) while she is a target other than `to`
            .filter(|&e| {
                !(g.perm(e).name == "Swiftfoot Boots"
                    && g.perm(e).attached.is_none_or(|t| !live(g, t))
                    && cands.iter().any(|&c| c != to && g.perm(c).name == "Tymna the Weaver"))
            })
            .filter_map(|e| {
                let v = value(g, p, e, to);
                match g.perm(e).attached.filter(|&t| live(g, t)) {
                    Some(t) if v <= value(g, p, e, t) => None, // a worn piece moves only to a better holder
                    Some(_) => Some((e, v, false)),
                    None => Some((e, v, true)),
                }
            })
            .collect();
        if kept.is_empty() {
            continue;
        }
        kept.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal).then(b.2.cmp(&a.2)));
        let score =
            holder_score(g, to) + if single { kept[0].1 + 2.0 } else { kept.iter().map(|k| k.1 + 2.0).sum::<f64>() };
        if best.as_ref().is_none_or(|b| score > b.2) {
            best = Some((to, kept.iter().map(|k| k.0).collect(), score));
        }
    }
    best.map(|(to, es, _)| (to, es))
}

/// the Equipment p most wants moved onto `to`: a loose one first
fn best_pull(g: &Game, p: PlayerId, to: PermId) -> Option<PermId> {
    let es: Vec<PermId> = pullable(g, p, to).into_iter().filter(|&e| g.perm(e).attached != Some(to)).collect();
    max_by(&es, |e| {
        let loose = g.perm(e).attached.is_none_or(|t| !live(g, t));
        if loose { 10.0 } else { 0.0 }
    })
}

/// Kor Outfitter: when it enters, you may attach target Equipment you control to target creature you control (the
/// best holder, Cloud when he is out; a loose Equipment, or one worn by a worse creature)
fn outfitter_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if crate::human::is_human(g, o) {
        return crate::human::cloud::outfitter(g, src); // the person chooses the Equipment and the creature
    }
    let cols = colors_of(g, src); // Kor Outfitter is white: protection from white stops its target
    // the Equipment and the creature: the yoshimaru seat scores the pair (no protection from white on Walking Ballista)
    let pick = |g: &Game| -> Option<(PermId, PermId)> {
        if g.player(o).key == "yoshimaru" {
            let (to, es) = yoshimaru_attach(g, o, cols, true)?;
            return es.first().map(|&e| (e, to));
        }
        let to = best_holder_from(g, o, cols)?;
        best_pull(g, o, to).map(|e| (e, to))
    };
    if pick(g).is_none() || !may_window(g, o, Some(src), "attach Equipment", Some(5.0))? {
        return Ok(());
    }
    // targets are chosen again as it resolves: the same choice, if still legal
    if let Some((e, to)) = pick(g) {
        attach(g, e, to);
        super::tymna_cards::note_equip_holder(g, o, e, to); // the yoshimaru seat's holder stat (any other seat: nothing)
    }
    Ok(())
}

/// Brass Squire's Equipment and the creature to put it on: the best holder other than Squire itself
fn squire_target(g: &Game, p: PlayerId, src: PermId) -> Option<(PermId, PermId)> {
    let cs: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| m != src && live(g, m) && g.is_creature(m) && !g.perm(m).noatk)
        .collect();
    let to = max_by(&cs, |m| holder_score(g, m))?;
    Some((best_pull(g, p, to)?, to))
}

/// {T}: attach target Equipment you control to target creature you control
fn squire_go(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    if !live(g, src) || g.perm(src).tapped || g.perm(src).sick {
        return Ok(false);
    }
    let Some((e, to)) = squire_target(g, p, src) else { return Ok(false) };
    g.perm_mut(src).tapped = true;
    if ability_window(g, p, Some(src), "attach Equipment", Some(5.0), Some(to))? && live(g, e) && live(g, to) {
        attach(g, e, to);
    }
    Ok(true)
}

/// before combat on your turn, Brass Squire moves an Equipment onto the best holder (a free equip, no sorcery timing)
fn squire_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if owner(g, src) != p || !live(g, src) || x.tapped || x.sick || post != Some(false) || g.active != Some(p) {
        return Ok(vec![]);
    }
    let Some((e, to)) = squire_target(g, p, src) else { return Ok(vec![]) };
    Ok(vec![Opt {
        utility: 5.5 + if name_of(g, to) == CLOUD { 1.5 } else { 0.0 },
        label: format!("Brass Squire: attach {} to {}", name_of(g, e), name_of(g, to)),
        act: Some(Action::Ability { src, f: squire_go, arg: 0 }),
    }])
}

// ------------------------------------------------------------------ Puresteel Paladin
/// Puresteel Paladin: whenever an Equipment you control enters, you may draw a card
fn puresteel_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    let o = owner(g, src);
    if owner(g, m) == o && live(g, src) && is_equipment(g, m) && may_window(g, o, Some(src), "draw a card", Some(4.0))?
    {
        draw(g, o, 1, false)?;
    }
    Ok(())
}

// ------------------------------------------------------------------ the enter-and-attach Equipment
/// Magitek Scythe: when it enters, you may attach it to target creature you control; if you do, that creature gains
/// first strike until end of turn and must be blocked this turn if able
fn scythe_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    let Some(to) = best_holder(g, o) else { return Ok(()) };
    if may_window(g, o, Some(src), "attach to a creature", Some(5.0))? && attach(g, src, to) {
        super::partials::eot_kw(g, to, "first strike");
        super::partials::eot_kw(g, to, "must be blocked");
    }
    Ok(())
}

/// Squire's Lightblade: when it enters, attach it to target creature you control; that creature gains first strike
/// until end of turn
fn lightblade_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    let Some(to) = best_holder(g, o) else { return Ok(()) };
    if trigger_window(g, o, Some(src), "attach to a creature", Some(5.0))? && attach(g, src, to) {
        super::partials::eot_kw(g, to, "first strike");
    }
    Ok(())
}

/// Job select (White Mage's Staff, Dragoon's Lance, Samurai's Katana): when it enters, create a 1/1 colorless Hero
/// creature token, then attach this to it
pub fn staff_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if !trigger_window(g, o, Some(src), "job select", Some(5.0))? {
        return Ok(());
    }
    let spec =
        Tokens { tgh: Some(1), color: Some(crate::cards::Colors::NONE), types: vec!["hero"], ..Tokens::new(1, 1) };
    if let Some(&hero) = make_tokens(g, o, spec)?.first() {
        attach(g, src, hero);
    }
    Ok(())
}

// ------------------------------------------------------------------ Cid, Helitrooper
/// Cid, Freeflier Pilot: Equipment and Vehicle spells you cast cost {1} less
fn cid_cost(g: &Game, src: Src, caster: PlayerId, c: CardId) -> i32 {
    let d = g.db.get(c);
    if caster == owner(g, src) && live(g, src) && (d.has_subtype("equipment") || d.has_subtype("vehicle")) {
        -1
    } else {
        0
    }
}

/// Jump: during your turn, Cid has flying
fn cid_flying(g: &Game, src: Src, m: PermId, kw: crate::sym::Sym) -> bool {
    m == src && kw == "flying" && g.active == Some(owner(g, src))
}

/// the Equipment or Vehicle card Cid should fetch back: the best by worth, one worth casting
fn cid_target(g: &Game, p: PlayerId) -> Option<CardId> {
    let cs: Vec<CardId> = g
        .player(p)
        .gy
        .iter()
        .copied()
        .filter(|&c| g.db.get(c).has_subtype("equipment") || g.db.get(c).has_subtype("vehicle"))
        .collect();
    max_by(&cs, |c| crate::engine::tutors::card_worth(g, p, c, true))
}

/// {2}, {T}: return target Equipment or Vehicle card from your graveyard to your hand
fn cid_options(g: &mut Game, src: Src, p: PlayerId, post: Option<bool>) -> Res<Vec<Opt>> {
    let x = g.perm(src);
    if p != owner(g, src) || post.is_none() || x.tapped || x.sick || !live(g, src) || !can_pay(g, p, 2, "", false) {
        return Ok(vec![]);
    }
    if cid_target(g, p).is_none() {
        return Ok(vec![]);
    }
    Ok(vec![Opt {
        utility: 5.5,
        label: "Cid: return an Equipment".into(),
        act: Some(Action::Ability { src, f: cid_regrow, arg: 0 }),
    }])
}

fn cid_regrow(g: &mut Game, src: PermId, p: PlayerId, _arg: i64) -> Res<bool> {
    let Some(c) = cid_target(g, p) else { return Ok(false) };
    if !can_pay(g, p, 2, "", false) || g.perm(src).tapped {
        return Ok(false);
    }
    if !pay(g, p, 2, "", false)? {
        return Ok(false);
    }
    g.perm_mut(src).tapped = true;
    if ability_window(g, p, Some(src), "return an Equipment", None, None)?
        && let Some(i) = g.player(p).gy.iter().position(|&x| x == c)
    {
        g.player_mut(p).gy.remove(i);
        g.player_mut(p).hand.push(c);
        g.player_mut(p).seen.insert(c);
        crate::glog!(g, "    Cid returns {}", card_name(g, c));
    }
    Ok(true)
}

/// Helitrooper: whenever it attacks, another target attacking creature gains flying until end of turn
fn helitrooper_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if owner(g, src) != p || !atk.contains(&src) {
        return Ok(vec![]);
    }
    let cs: Vec<PermId> = atk
        .iter()
        .copied()
        .filter(|&m| m != src && live(g, m) && !g.perm(m).fly && !crate::dsl::has_kw(g, m, "flying"))
        .collect();
    if crate::human::is_human(g, p) {
        // practice mode: "another target attacking creature" is the person's pick (any other attacker), asked after
        // the table's window (the engine probes a trigger up to its first window: a question before it is asked twice)
        let others: Vec<PermId> = atk.iter().copied().filter(|&m| m != src && live(g, m)).collect();
        if others.is_empty() || !trigger_window(g, p, Some(src), "another attacker gains flying", Some(4.0))? {
            return Ok(vec![]);
        }
        let t = crate::human::gaps_t2::pick_target(
            g,
            p,
            &others,
            "Helitrooper: which attacking creature gains flying?",
            None,
        )?;
        if let Some(t) = t.filter(|&t| live(g, t)) {
            super::partials::eot_kw(g, t, "flying");
        }
        return Ok(vec![]);
    }
    let Some(t) = max_by(&cs, |m| epow(g, m) as f64) else { return Ok(vec![]) };
    if trigger_window(g, p, Some(src), "another attacker gains flying", Some(4.0))? && live(g, t) {
        super::partials::eot_kw(g, t, "flying");
    }
    Ok(vec![])
}

// ------------------------------------------------------------------ Conformer Shuriken, Explorer's Scope
/// the creature wearing Equipment e, if it is among the attackers of p
fn wearer_attacking(g: &Game, e: PermId, p: PlayerId, atk: &[PermId]) -> Option<PermId> {
    let t = g.perm(e).attached?;
    (owner(g, e) == p && live(g, e) && live(g, t) && atk.contains(&t)).then_some(t)
}

/// Conformer Shuriken: the equipped creature has "whenever this creature attacks, tap target creature defending
/// player controls. If that creature has greater power than this creature, put a number of +1/+1 counters on this
/// creature equal to the difference"
fn shuriken_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], d: PlayerId) -> Res<Vec<PermId>> {
    let Some(me) = wearer_attacking(g, src, p, atk) else { return Ok(vec![]) };
    let cands: Vec<PermId> = g
        .player(d)
        .perms
        .iter()
        .copied()
        .filter(|&m| live(g, m) && g.is_creature(m) && !crate::engine::values::untargetable(g, m))
        .collect();
    let gain = |g: &Game, m: PermId| (epow(g, m) - epow(g, me)).max(0) as f64;
    let Some(t) = max_by(&cands, |m| (if g.perm(m).tapped { 0.0 } else { pval(g, m) }) + gain(g, m)) else {
        return Ok(vec![]);
    };
    if !trigger_window(g, p, Some(src), "tap a creature", Some(5.0))? || !live(g, t) || !live(g, me) {
        return Ok(vec![]);
    }
    if !crate::engine::ward::pay_ward(g, p, t)? {
        return Ok(vec![]);
    }
    g.perm_mut(t).tapped = true;
    let diff = epow(g, t) - epow(g, me);
    crate::glog!(g, "    Conformer Shuriken taps {}", g.perm(t).name);
    if diff > 0 {
        repl::put_plus(g, me, diff);
        crate::glog!(g, "    {} gets {} +1/+1 counter(s)", g.perm(me).name, diff);
    }
    Ok(vec![])
}

/// Explorer's Scope: whenever equipped creature attacks, look at the top card of your library; if it's a land card,
/// you may put it onto the battlefield tapped
fn scope_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if wearer_attacking(g, src, p, atk).is_none() {
        return Ok(vec![]);
    }
    if g.player(p).library.is_empty() || !trigger_window(g, p, Some(src), "look at the top card", Some(3.0))? {
        return Ok(vec![]);
    }
    let Some(&top) = g.player(p).library.last() else { return Ok(vec![]) };
    if g.db.get(top).land {
        g.player_mut(p).library.pop();
        crate::glog!(g, "    Explorer's Scope puts {} onto the battlefield tapped", card_name(g, top));
        crate::engine::turn::land_put_in(g, p, top, crate::engine::turn::PutIn::TAPPED)?;
    }
    Ok(vec![])
}

// ------------------------------------------------------------------ Magnetic Snuffler, Jocasta, Zack Fair
/// Magnetic Snuffler: when it enters, return target Equipment card from your graveyard to the battlefield attached to
/// it
fn snuffler_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    let cs: Vec<CardId> = g.player(o).gy.iter().copied().filter(|&c| is_equipment_card(g, c)).collect();
    let Some(c) = max_by(&cs, |c| crate::engine::tutors::card_worth(g, o, c, true)) else { return Ok(()) };
    if !trigger_window(g, o, Some(src), "return an Equipment", Some(5.0))? {
        return Ok(());
    }
    let Some(i) = g.player(o).gy.iter().position(|&x| x == c) else { return Ok(()) };
    g.player_mut(o).gy.remove(i);
    let e = enter(g, o, c, Enter { sick: false, ..Default::default() })?;
    attach(g, e, src);
    Ok(())
}

/// Whenever you sacrifice an artifact, put a +1/+1 counter on this creature
fn snuffler_sacrifice(g: &mut Game, src: Src, p: PlayerId, what: Sacrificed) -> Res {
    if p != owner(g, src) || !live(g, src) {
        return Ok(());
    }
    let artifact = match what {
        Sacrificed::Perm(m) => g.perm(m).cd.is_some_and(|c| g.db.get(c).types.has(Types::ARTIFACT)),
        Sacrificed::Token(k) => matches!(&*k, "Treasure" | "Food" | "Clue"),
        Sacrificed::Card(_) => false,
    };
    if artifact {
        repl::put_plus(g, src, 1);
    }
    Ok(())
}

/// Jocasta: whenever your commander deals combat damage to a player, put a +1/+1 counter on Jocasta
fn jocasta_damage(g: &mut Game, src: Src, p: PlayerId, a: PermId, _d: PlayerId, dmg: i32) -> Res {
    if p == owner(g, src) && dmg > 0 && live(g, src) && g.perm(a).is_cmd && owner(g, a) == p {
        repl::put_plus(g, src, 1);
    }
    Ok(())
}

/// Jocasta in the graveyard: whenever you attack with your commander, you may return her to the battlefield tapped
/// and attacking (called from `combat::attack_triggers_once`)
pub fn jocasta_attack(g: &mut Game, p: PlayerId, atk: &[PermId]) -> Res<Vec<PermId>> {
    if g.player(p).key != KEY || !atk.iter().any(|&m| g.perm(m).is_cmd && owner(g, m) == p) {
        return Ok(vec![]);
    }
    let Some(c) = g.player(p).gy.iter().copied().find(|&c| card_name(g, c) == "Jocasta, Automaton Avenger") else {
        return Ok(vec![]);
    };
    if !may_window_card(
        g,
        p,
        c,
        "return Jocasta attacking",
        "Jocasta, Automaton Avenger: return her to the battlefield tapped and attacking?",
    )? {
        return Ok(vec![]);
    }
    let Some(i) = g.player(p).gy.iter().position(|&x| x == c) else { return Ok(vec![]) };
    g.player_mut(p).gy.remove(i);
    let m = enter(g, p, c, Enter { sick: false, ..Default::default() })?;
    g.perm_mut(m).tapped = true;
    Ok(vec![m])
}

/// Zack Fair enters with a +1/+1 counter on it
fn zack_enters(g: &mut Game, _p: PlayerId, m: PermId) -> Res {
    repl::put_plus(g, m, 1);
    Ok(())
}

/// {1}, Sacrifice Zack Fair: target creature you control gains indestructible until end of turn; put Zack's counters
/// on that creature and attach an Equipment that was attached to Zack to that creature. No AI path activates it
/// since the hand AI's deletion (`cloud_protect` did); the rules are tested in `tests/cards_cloud.rs`.
pub fn zack_sacrifice(g: &mut Game, src: PermId, p: PlayerId, target: i64) -> Res<bool> {
    zack_sacrifice_with(g, src, p, target, None)
}

/// `zack_sacrifice` with the Equipment that moves chosen by a person (`None`: the AI's, the most valuable one)
pub fn zack_sacrifice_with(g: &mut Game, src: PermId, p: PlayerId, target: i64, pick: Option<PermId>) -> Res<bool> {
    let t = PermId(target as u32);
    let cols = colors_of(g, src); // Zack Fair is white: a creature with protection from white is no target
    if !live(g, src)
        || !live(g, t)
        || t == src
        || owner(g, t) != p
        || protected_from(g, t, cols)
        || !can_pay(g, p, 1, "", false)
    {
        return Ok(false);
    }
    if !pay(g, p, 1, "", false)? {
        return Ok(false);
    }
    let counters = g.perm(src).plus.max(0);
    // "attach an Equipment that was attached to Zack Fair": one, the most valuable
    let all = equipment_on(g, src);
    let worn: Vec<PermId> = match pick.filter(|e| all.contains(e)) {
        Some(e) => vec![e],
        None => max_by(&all, |e| pval(g, e)).into_iter().collect(),
    };
    crate::engine::zones::die(g, src, intern("sac"))?; // Zack is sacrificed as a cost: it happens first
    crate::engine::stack::ability_run_w(
        g,
        p,
        Some(src),
        None,
        "sacrifice: indestructible",
        Some(8.0),
        Some(t),
        0.0,
        |g, is_copy| {
            let mut t = t;
            if is_copy && crate::human::is_human(g, p) {
                // "you may choose a new target for the copy": another creature you control
                let now: Vec<PermId> =
                    g.player(p).perms.iter().copied().filter(|&x| x != src && live(g, x) && g.is_creature(x)).collect();
                let prompt = "The copy of Zack Fair's ability: which creature gains indestructible?";
                if !now.is_empty()
                    && let Some(x) =
                        crate::human::cards::pick_perm(g, p, "target", prompt, &now, Some("keep the target"))?
                {
                    t = x;
                }
            }
            if live(g, t) && !protected_from(g, t, cols) {
                super::partials::eot_kw(g, t, "indestructible");
                repl::put_plus(g, t, counters);
                for &e in &worn {
                    attach(g, e, t);
                }
                crate::glog!(
                    g,
                    "    {} gains indestructible; Zack's counters and Equipment move to it",
                    g.perm(t).name
                );
            }
            Ok(())
        },
    )?;
    Ok(true)
}

// ------------------------------------------------------------------ Unfinished Business
/// Unfinished Business: return target creature card from your graveyard to the battlefield, then return up to two
/// target Aura and/or Equipment cards from your graveyard to the battlefield attached to that creature
fn unfinished_business(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &crate::state::Ctx) -> Res<crate::sym::Sym> {
    let cre: Vec<CardId> = g.player(p).gy.iter().copied().filter(|&c| g.db.get(c).creature).collect();
    let attach_value = |g: &Game, cd: CardId| -> f64 {
        g.player(p)
            .gy
            .iter()
            .filter(|&&e| is_equipment_card(g, e))
            .map(|&e| crate::engine::tutors::card_worth(g, p, e, true))
            .sum::<f64>()
            .min(20.0)
            + if &*g.db.get(cd).name == CLOUD { 30.0 } else { 0.0 }
            + g.db.get(cd).bomb as f64
            + g.db.get(cd).cmc as f64
    };
    let Some(cd) = max_by(&cre, |c| attach_value(g, c)) else { return Ok(intern("gy")) };
    let i = g.player(p).gy.iter().position(|&x| x == cd).unwrap();
    g.player_mut(p).gy.remove(i);
    let m = enter(g, p, cd, Enter::default())?;
    // up to two Auras and/or Equipment, the most useful first
    let mut cands: Vec<CardId> = g
        .player(p)
        .gy
        .iter()
        .copied()
        .filter(|&e| {
            is_equipment_card(g, e)
                || (g.db.get(e).has_subtype("aura")
                    && g.registry.get(e).and_then(|i| i.aura).is_some_and(|a| a.target == "own"))
        })
        .collect();
    cands.sort_by(|&a, &b| {
        crate::engine::tutors::card_worth(g, p, b, true)
            .partial_cmp(&crate::engine::tutors::card_worth(g, p, a, true))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for e in cands.into_iter().take(2) {
        if !live(g, m) {
            break;
        }
        let Some(i) = g.player(p).gy.iter().position(|&x| x == e) else { continue };
        g.player_mut(p).gy.remove(i);
        if is_equipment_card(g, e) {
            let em = enter(g, p, e, Enter { sick: false, ..Default::default() })?;
            attach(g, em, m);
        } else {
            g.attach_to = Some(m);
            let r = enter(g, p, e, Enter::default());
            g.attach_to = None;
            r?;
        }
    }
    Ok(intern("gy"))
}

// ------------------------------------------------------------------ Registration
pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    r.card(db, CLOUD)?.etb = Some(cloud_etb);
    let c = r.card(db, NARSIL)?;
    c.attack = Some(narsil_attack);
    c.prio = Some(narsil_prio);
    r.card(db, "Hero's Blade")?.etb = Some(blade_etb);
    let c = r.card(db, "Armory Automaton")?;
    c.etb = Some(armory_etb);
    c.attack = Some(armory_attack);
    r.card(db, "Beatrix, Loyal General")?.combat_start = Some(beatrix_combat);
    r.card(db, "Puresteel Paladin")?.etb = Some(puresteel_etb);
    let c = r.card(db, "Magitek Scythe")?;
    c.etb = Some(scythe_etb);
    c.prio = Some(body_prio);
    let c = r.card(db, "Squire's Lightblade")?;
    c.etb = Some(lightblade_etb);
    c.prio = Some(body_prio);
    r.card(db, "White Mage's Staff")?.etb = Some(staff_etb);
    let c = r.card(db, "Cid, Freeflier Pilot")?;
    c.cost = Some(cid_cost);
    c.grant_kw = Some(cid_flying);
    c.options = Some(cid_options);
    r.card(db, "Helitrooper")?.attack = Some(helitrooper_attack);
    r.card(db, "Kor Outfitter")?.etb = Some(outfitter_etb);
    r.card(db, "Brass Squire")?.options = Some(squire_options);
    r.card(db, "Conformer Shuriken")?.attack = Some(shuriken_attack);
    r.card(db, "Explorer's Scope")?.attack = Some(scope_attack);
    let c = r.card(db, "Magnetic Snuffler")?;
    c.etb = Some(snuffler_etb);
    c.sacrifice = Some(snuffler_sacrifice);
    let c = r.card(db, "Jocasta, Automaton Avenger")?;
    c.combat_damage = Some(jocasta_damage);
    let c = r.card(db, "Zack Fair")?;
    c.as_enters = Some(zack_enters);
    r.card(db, "Unfinished Business")?.resolve = Some(unfinished_business);
    r.card(db, "Open the Armory")?.resolve = Some(open_the_armory);
    register_ds(r, db)?;
    register_gaps(r, db)?;
    Ok(())
}

// ------------------------------------------------------------------ the AI plan
fn creatures_out(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| live(g, m) && g.is_creature(m)).count()
}

/// the Equipment that attach as they enter: only with a creature to wear them (registered as the card's own `prio`,
/// which also keeps the compiled value from casting them without one)
fn body_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if creatures_out(g, p) > 0 { 66 } else { 0 }
}

/// what entering again is worth for Cloud (read by the blink choices in `common::blink_value` and
/// `mine::etb_value`): his search finds an Equipment, but he lets go of what he wears. 0 for anything else.
pub fn reenter_value(g: &Game, p: PlayerId, m: PermId) -> f64 {
    if name_of(g, m) != CLOUD || g.perm(m).phased {
        return 0.0;
    }
    let found = cloud_pick(g, p).map_or(0.0, |c| crate::engine::tutors::card_worth(g, p, c, false));
    let worn: f64 = equipment_on(g, m)
        .iter()
        .map(|&e| 0.5 * g.perm(e).cd.map_or(0.0, |c| crate::engine::tutors::card_worth(g, p, c, false)))
        .sum();
    (found - worn).max(0.0)
}

/// the plan milestone `cloud`: the first attack by an equipped Cloud (read by `report::plan_turn`)
pub fn plan_milestone(g: &mut Game, p: PlayerId, atk: &[PermId]) {
    if g.player(p).key == KEY && atk.iter().any(|&m| name_of(g, m) == CLOUD && !equipment_on(g, m).is_empty()) {
        let turns = g.player(p).turns;
        g.player_mut(p).milestone.entry("cloud").or_insert(turns);
    }
}

/// rule 903.9b: when Cloud would go to his owner's hand, the owner may leave him there, and casting him from the hand
/// costs no commander tax
pub fn cmd_stays_in_hand(g: &Game, owner: PlayerId) -> bool {
    g.player(owner).key == KEY || g.player(owner).key == crate::impls::garland::KEY
}

/// what makes equipping cheap for p right now: (equips are about free, Auriok Steelshapers out). Puresteel Paladin
/// with metalcraft (counting the piece about to be cast), Ardenn on the battlefield (re-attaches every combat) and
/// Kor Outfitter in hand (attaches on entering) make equips free.
fn equip_engine(g: &Game, p: PlayerId) -> (bool, u32) {
    let artifacts = g.player(p).perms.iter().filter(|&&m| live(g, m) && is_artifact(g, m)).count();
    let puresteel = creature_named(g, p, "Puresteel Paladin").is_some() && artifacts + 1 >= 3;
    let ardenn = creature_named(g, p, "Ardenn, Intrepid Archaeologist").is_some();
    let outfitter = in_hand(g, p, "Kor Outfitter");
    let shapers = g.player(p).perms.iter().filter(|&&s| live(g, s) && name_of(g, s) == STEELSHAPER).count() as u32;
    (puresteel || ardenn || outfitter, shapers)
}

/// mana value of casting c now (generic plus coloured pips, after cost changes)
fn cast_cost(g: &Game, p: PlayerId, c: CardId) -> u32 {
    let (n, pips) = crate::engine::mana::cost_of(g, p, c);
    n + pips.chars().filter(|ch| ch.is_ascii_alphabetic()).count() as u32
}

// ------------------------------------------------------------------ double strike package (cloud-ds)
const HERITAGE: &str = "Duelist's Heritage";
const WILL: &str = "Akroma's Will";

fn has_trigger_sword(g: &Game, p: PlayerId) -> bool {
    cloud_of(g, p).is_some_and(|cl| {
        equipment_on(g, cl).iter().any(|&e| {
            matches!(name_of(g, e), "Sword of Fire and Ice" | "Sword of Feast and Famine" | "Sword of Hearth and Home")
        })
    })
}

/// Duelist's Heritage: "Whenever one or more creatures attack, you may have target attacking creature gain double
/// strike until end of turn." The AI always takes it, on the attacker that gains most: Cloud, then the biggest.
/// (Any attack of its controller's; fired once per attack declaration.)
fn heritage_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    if g.perm(src).owner != p || !live(g, src) {
        return Ok(vec![]);
    }
    let pool: Vec<PermId> = atk
        .iter()
        .copied()
        .filter(|&m| {
            live(g, m) && !crate::engine::combat::double_strike(g, m) && !crate::engine::values::untargetable(g, m)
        })
        .collect();
    let score = |g: &Game, m: PermId| {
        let mut s = epow(g, m) as f64;
        if name_of(g, m) == CLOUD {
            s += 20.0 + 10.0 * (!equipment_on(g, m).is_empty()) as i32 as f64; // the doubled Sword triggers
        }
        s
    };
    let Some(t) = max_by(&pool, |m| score(g, m)) else { return Ok(vec![]) };
    if trigger_window(g, p, Some(src), "double strike", None)? && live(g, t) {
        crate::impls::partials::eot_kw(g, t, intern("double strike"));
        crate::glog!(g, "    {} gains double strike (Duelist's Heritage)", g.perm(t).name);
    }
    Ok(vec![])
}

/// Akroma's Will ({3}{W}, instant): after blockers, on the attacker's turn, when double strike adds real damage (Cloud
/// wearing a Sword, or at least 4 extra points from unblocked attackers). Mode one always (flying, vigilance, double
/// strike); mode two too while a commander is on the battlefield (lifelink, indestructible, protection from each
/// color). Not modeled: casting it on an opponent's turn for the protection mode alone.
fn will_blocks(
    g: &mut Game,
    c: CardId,
    p: PlayerId,
    atk: &[PermId],
    _d: PlayerId,
    assign: &mut Vec<(PermId, PermId)>,
) -> Res {
    if card_name(g, c) != WILL || !g.player(p).hand.contains(&c) || !can_pay_spell(g, p, c, 3, "W", false) {
        return Ok(());
    }
    let open: Vec<PermId> = atk
        .iter()
        .copied()
        .filter(|&m| live(g, m) && g.is_creature(m) && !assign.iter().any(|x| x.0 == m))
        .filter(|&m| !crate::engine::combat::double_strike(g, m))
        .collect();
    let extra: i32 = open.iter().map(|&m| epow(g, m)).ssum();
    let cloud_swung = open.iter().any(|&m| name_of(g, m) == CLOUD && has_trigger_sword(g, p));
    if !(cloud_swung || extra >= 4) {
        return Ok(());
    }
    if !crate::engine::cast::castable(g, p, c, "hand") {
        return Ok(());
    }
    let pay = |h: &mut Game| pay_spell(h, p, c, 3, "W", false);
    let _ = crate::engine::cast::cast_held(g, p, c, "hand", "hand", crate::state::Ctx::default(), pay)?;
    Ok(())
}

fn will_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &crate::state::Ctx) -> Res<crate::sym::Sym> {
    let both = g.player(p).perms.iter().any(|&m| live(g, m) && g.perm(m).is_cmd);
    for m in g.player(p).perms.clone() {
        if !live(g, m) || !g.is_creature(m) {
            continue;
        }
        for k in ["flying", "vigilance", "double strike"] {
            crate::impls::partials::eot_kw(g, m, intern(k));
        }
        if both {
            for k in ["lifelink", "indestructible", "pro_colors"] {
                crate::impls::partials::eot_kw(g, m, intern(k));
            }
        }
    }
    crate::glog!(
        g,
        "    {}'s creatures gain double strike{}",
        g.player(p).name,
        if both { " and protection" } else { "" }
    );
    Ok(intern("gy"))
}

/// cast priority of the package: Heritage once Cloud is out, Fireshrieker as Equipment (more with a Sword to fire
/// twice), the Will never in a main phase (it is cast from `will_blocks`)
fn ds_prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    match card_name(g, c) {
        WILL => 0,
        HERITAGE => {
            if cloud_of(g, p).is_some() {
                66
            } else {
                40
            }
        }
        _ => {
            if has_trigger_sword(g, p) {
                68
            } else {
                54
            }
        }
    }
}

pub fn register_ds(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, HERITAGE)?;
    c.attack = Some(heritage_attack);
    c.prio = Some(ds_prio);
    crate::impls::partials::at_once(c, crate::hooks::Event::Attack, false);
    let c = r.card(db, WILL)?;
    c.resolve = Some(will_resolve);
    c.hand_blocks = Some(will_blocks);
    c.prio = Some(ds_prio);
    r.card(db, "Fireshrieker")?.prio = Some(ds_prio);
    Ok(())
}

// ------------------------------------------------------------------ audit fixes (ai-audit cv)
/// Open the Armory: search for an Aura or Equipment card (the DSL row had no filter and fetched Sol Ring, Cid ...).
fn open_the_armory(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &crate::state::Ctx) -> Res<crate::sym::Sym> {
    let ok = |g: &Game, c: CardId| g.db.get(c).has_subtype("equipment") || g.db.get(c).has_subtype("aura");
    super::t1::tutor_named(g, p, &ok, 1, "hand", "Open the Armory")?;
    Ok(intern("gy"))
}

// ------------------------------------------------------------------ Andúril, Narsil Reforged
const NARSIL: &str = "Andúril, Narsil Reforged";

/// Ascend: ten or more permanents (lands count; the engine's one rule for the city's blessing) give the city's
/// blessing for the rest of the game, remembered in the player's stats once seen
fn city_blessing(g: &mut Game, p: PlayerId) -> bool {
    let key = intern("city_blessing");
    if g.player(p).stats.get(&key).is_some_and(|&n| n > 0) {
        return true;
    }
    if g.player(p).perms.len() + g.player(p).lands.len() >= 10 {
        g.player_mut(p).stat(key, 1);
        crate::glog!(g, "    {} has the city's blessing", g.player(p).name);
        return true;
    }
    false
}

/// **Andúril, Narsil Reforged**: "Ascend. Whenever equipped creature attacks, put a +1/+1 counter on each creature you
/// control. If you have the city's blessing, put two +1/+1 counters on each creature you control instead. Equip {3}."
/// (Cloud's doubling queues this trigger twice while the Equipment is on him.)
fn narsil_attack(g: &mut Game, src: Src, p: PlayerId, atk: &[PermId], _d: PlayerId) -> Res<Vec<PermId>> {
    let Some(host) = g.perm(src).attached else { return Ok(vec![]) };
    if g.perm(src).owner != p || !atk.contains(&host) || !live(g, host) {
        return Ok(vec![]);
    }
    if !trigger_window(g, p, Some(src), "+1/+1 counters on each creature", Some(3.0))? {
        return Ok(vec![]);
    }
    let n = if city_blessing(g, p) { 2 } else { 1 };
    let mine: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&m| live(g, m) && g.is_creature(m)).collect();
    for m in mine {
        repl::put_plus(g, m, n);
    }
    Ok(vec![])
}

fn narsil_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    // two mana for a counter on every creature each swing: early, and better the wider the team (and Cloud's doubling)
    let team = g.player(p).perms.iter().filter(|&&m| live(g, m) && g.is_creature(m)).count();
    if cloud_of(g, p).is_some() || team >= 2 { 79 } else { 66 }
}

// ------------------------------------------------------------------ Judgment of Alexander
// (rust/agents/cloud-gaps.md) {2}{W} instant: "Prevent all damage that would be dealt to you this turn by sources your
// opponents control. Whenever damage from a creature is prevented this way, each commander creature you control deals
// damage equal to its power to that creature."
//
// The shield is a per-turn flag on the caster (`flag_turn`, like Ultimate Magic: Holy's), read by
// `engine::life::prevents_damage` (so combat damage, burn and every other damage to the player) and by
// `values::shielded` (the attack and burn AIs look elsewhere). The strike back is a trigger per prevented creature,
// run after combat damage by `engine::combat` (`judgment_strike`). Simplification: damage a creature deals outside
// combat (a ping) is prevented but has no strike back, because noncombat damage to a player carries no source
// permanent; the commanders' damage is added into one source per creature.
pub const JUDGMENT: &str = "Judgment of Alexander";
const JUDGMENT_FLAG: &str = "judgment_shield";
const EQUIP_FLAG: &str = "equip_activated";

fn flag_on(g: &Game, p: PlayerId, key: &str) -> bool {
    g.player(p).flag_turn.get(&intern(key)) == Some(&g.turn_stamp())
}

fn flag_set(g: &mut Game, p: PlayerId, key: &str) {
    let st = g.turn_stamp();
    g.player_mut(p).flag_turn.insert(intern(key), st);
}

/// p's Judgment of Alexander is in force this turn (damage to p from an opponent is prevented)
pub fn judgment_up(g: &Game, p: PlayerId) -> bool {
    flag_on(g, p, JUDGMENT_FLAG)
}

/// damage to p from a source src's controller controls is prevented by Judgment of Alexander (`prevents_damage`)
pub fn judgment_shield(g: &Game, p: PlayerId, src: Option<PlayerId>) -> bool {
    src.is_some_and(|s| s != p) && judgment_up(g, p)
}

/// p's commander creatures on the battlefield
fn cmd_creatures(g: &Game, p: PlayerId) -> Vec<PermId> {
    g.player(p).perms.iter().copied().filter(|&m| live(g, m) && g.is_creature(m) && g.perm(m).is_cmd).collect()
}

fn judgment_resolve(g: &mut Game, p: PlayerId, _c: CardId, _ctx: &crate::state::Ctx) -> Res<crate::sym::Sym> {
    flag_set(g, p, JUDGMENT_FLAG);
    crate::glog!(g, "    damage to {} from sources its opponents control is prevented this turn", g.player(p).name);
    Ok(intern("gy"))
}

/// p casts Judgment of Alexander (card c in hand) now, paying {2}{W}; true if it was cast
pub fn cast_judgment(g: &mut Game, p: PlayerId, c: CardId) -> Res<bool> {
    if judgment_up(g, p) || !g.player(p).hand.contains(&c) || !crate::engine::cast::castable(g, p, c, "hand") {
        return Ok(false);
    }
    let (gn, pips) = crate::engine::mana::cost_of(g, p, c);
    if !can_pay_price(g, p, c, gn, &pips, false) {
        return Ok(false);
    }
    let pay = |h: &mut Game| pay_price(h, p, c, gn, &pips, false);
    Ok(crate::engine::cast::cast_held(g, p, c, "hand", "hand", crate::state::Ctx::default(), pay)?.resolved())
}

fn judgment_in_hand(g: &Game, p: PlayerId) -> Option<CardId> {
    g.player(p).hand.iter().copied().find(|&c| card_name(g, c) == JUDGMENT)
}

/// the AI's answer to an attack on d (after blockers): cast it when the unblocked attackers are lethal or heavy, or
/// when the commanders' strike back kills an attacker worth killing. A trivial attack is let through.
fn judgment_defend(
    g: &mut Game,
    c: CardId,
    d: PlayerId,
    p: PlayerId,
    atk: &mut Vec<PermId>,
    assign: &mut Vec<(PermId, PermId)>,
) -> Res {
    if judgment_up(g, d) || !g.player(d).hand.contains(&c) {
        return Ok(());
    }
    let hits: Vec<PermId> =
        atk.iter().copied().filter(|&a| live(g, a) && owner(g, a) == p && !assign.iter().any(|x| x.0 == a)).collect();
    let dmg = crate::engine::combat::dealt_by(g, &hits, d);
    if dmg <= 0 {
        return Ok(());
    }
    let life = g.player(d).life;
    let cmd_pow: i32 = cmd_creatures(g, d).iter().map(|&m| epow(g, m).max(0)).ssum();
    let cmd_dmg_lethal =
        hits.iter().any(|&a| g.perm(a).is_cmd && crate::engine::values::cmd_dmg_by(g, d, p, a) + epow(g, a) >= 21);
    let killed: f64 =
        if cmd_pow > 0 { hits.iter().filter(|&&a| etgh(g, a) <= cmd_pow).map(|&a| pval(g, a)).sum() } else { 0.0 };
    let lethal = crate::engine::life::amount_kills(g, Some(p), d, dmg) || cmd_dmg_lethal;
    let heavy = dmg as f64 >= (6.0f64).max(life as f64 * 0.4);
    if lethal || heavy || (killed >= 5.0 && dmg >= 3) {
        cast_judgment(g, d, c)?;
    }
    Ok(())
}

/// the AI's answer to a big burn spell aimed at q (`stack::ai_respond`): cast it in response. True if it was cast.
pub fn judgment_respond(g: &mut Game, q: PlayerId, top: &crate::state::StackItem) -> Res<bool> {
    if top.ctx.face != Some(q) || top.controller == q || judgment_up(g, q) {
        return Ok(false);
    }
    let Some(c) = judgment_in_hand(g, q) else { return Ok(false) };
    let Some(spell) = top.card else { return Ok(false) };
    let rem = top.ctx.rem_kind.or_else(|| crate::engine::removal::rem_now(g, top.controller, spell));
    let n: i32 = rem.and_then(|k| k.strip_prefix("dmg")).and_then(|x| x.parse().ok()).unwrap_or(0);
    let life = g.player(q).life;
    let kills = crate::engine::life::damage_kills(g, Some(top.controller), None, q, n);
    if kills || n >= 6 || (n >= 4 && n * 2 >= life) {
        return cast_judgment(g, q, c);
    }
    Ok(false)
}

/// Whenever damage from a creature is prevented by Judgment of Alexander: each commander creature q controls deals
/// damage equal to its power to that creature (`hit`: the creatures, once per prevented damage; run by
/// `engine::combat` after combat damage). Nothing without a commander creature out.
pub fn judgment_strike(g: &mut Game, q: PlayerId, hit: &[PermId]) -> Res {
    for &a in hit {
        let cmds = cmd_creatures(g, q);
        if cmds.is_empty() {
            break;
        }
        if !live(g, a) || g.over {
            continue;
        }
        if !trigger_window(g, q, Some(cmds[0]), "commanders deal damage to the creature", Some(5.0))? {
            continue;
        }
        // each commander is the source of its own damage (deathtouch, infect, lifelink), all of it at once
        let hits: Vec<(Option<PermId>, PermId, i32)> =
            cmd_creatures(g, q).iter().map(|&m| (Some(m), a, epow(g, m).max(0))).collect();
        let n: i32 = hits.iter().map(|x| x.2).ssum();
        if n > 0 && live(g, a) {
            crate::glog!(g, "    Judgment of Alexander: {} takes {} from the commanders", g.perm(a).name, n);
            let lifelink: Vec<bool> =
                hits.iter().map(|x| x.0.is_some_and(|c| crate::engine::life::has_lifelink(g, c))).collect();
            let dealt = crate::engine::life::damage_by_sources(g, q, &hits)?;
            for ((hit, ll), d) in hits.iter().zip(lifelink).zip(dealt) {
                if let Some(c) = hit.0 {
                    crate::engine::life::lifelink(g, c, ll, d)?;
                }
            }
        }
    }
    Ok(())
}

// ------------------------------------------------------------------ Forge Anew
// {2}{W} enchantment: "When this enchantment enters, return target Equipment card from your graveyard to the
// battlefield. During your turn, you may activate equip abilities any time you could cast an instant. You may pay {0}
// rather than pay the equip cost of the first equip ability you activate during each of your turns."
//
// The enter trigger is card code (the compiled `reanimate` had no Equipment filter and returned the best card of any
// type). The free first equip is in `equip_cost` (read by every equip: the AI's options, practice mode, the combos);
// `note_equip` records the first activation. The instant-speed equips are the `blocks` hook below (the AI moves
// Equipment onto an unblocked attacker once blockers are declared) and `forge_instant` (practice mode's timing).
pub const FORGE_ANEW: &str = "Forge Anew";

fn forge_anew(g: &Game, p: PlayerId) -> Option<PermId> {
    g.player(p).perms.iter().copied().find(|&m| live(g, m) && name_of(g, m) == FORGE_ANEW)
}

/// p may activate equip abilities at instant speed now (Forge Anew, on p's own turn)
pub fn forge_instant(g: &Game, p: PlayerId) -> bool {
    g.active == Some(p) && forge_anew(g, p).is_some()
}

/// the next equip p activates costs {0} (Forge Anew, and none activated yet this turn)
pub fn forge_free(g: &Game, p: PlayerId) -> bool {
    forge_instant(g, p) && !flag_on(g, p, EQUIP_FLAG)
}

/// p activated an equip ability: the first of the turn is spent (every equip path calls this when it pays)
pub fn note_equip(g: &mut Game, p: PlayerId) {
    flag_set(g, p, EQUIP_FLAG);
}

fn forge_etb(g: &mut Game, src: Src, _p: PlayerId, m: PermId) -> Res {
    if m != src {
        return Ok(());
    }
    let o = owner(g, src);
    if crate::human::is_human(g, o) {
        return crate::human::cloud::forge_anew(g, src); // the person chooses the Equipment card
    }
    if crate::impls::t45_winota::jailed(g) {
        return Ok(()); // Soulless Jailer: permanent cards in graveyards can't enter
    }
    let eq: Vec<CardId> = g.player(o).gy.iter().copied().filter(|&c| is_equipment_card(g, c)).collect();
    let Some(c) = max_by(&eq, |c| crate::engine::tutors::card_worth(g, o, c, false)) else { return Ok(()) };
    if !trigger_window(g, o, Some(src), "return an Equipment from the graveyard", Some(6.0))? {
        return Ok(());
    }
    let gy = &mut g.player_mut(o).gy;
    let Some(i) = gy.iter().position(|&x| x == c) else { return Ok(()) };
    gy.remove(i);
    enter(g, o, c, Enter::default())?;
    crate::glog!(g, "    {} returns to the battlefield", card_name(g, c));
    Ok(())
}

/// what an Equipment is worth wearing, as the compiled card says (bonus power, equipped-creature triggers); 1 when the
/// card has no such data
fn equip_gain(g: &Game, e: PermId) -> f64 {
    use crate::dsl::model::Ability;
    let Some(cd) = g.perm(e).cd else { return 0.0 };
    let (mut v, mut known) = (0.0, false);
    for a in g.db.get(cd).abilities.iter() {
        match a {
            Ability::Static { kind, pow, .. } if kind == "equip_bonus" => {
                v += 0.5 * pow.unwrap_or(0) as f64;
                known = true;
            }
            Ability::Triggered { source: Some(s), .. } if s == "equipped" => {
                v += 2.0;
                known = true;
            }
            _ => {}
        }
    }
    if known { v } else { 1.0 }
}

/// the best equip to make now onto one of the unblocked attackers `unbl`: (Equipment, creature, cost). Equipment that
/// is loose or worn by a creature that is not attacking; free ones (Forge Anew's first, Puresteel Paladin) when they
/// are worth anything, paid ones ({2} or less) only when they add a lot. The free one goes to the most expensive.
fn forge_move(g: &Game, p: PlayerId, unbl: &[PermId], atk: &[PermId]) -> Option<(PermId, PermId, u32)> {
    let mut best: Option<(f64, PermId, PermId, u32)> = None;
    for e in my_equipment(g, p) {
        let Some(base) = crate::human::legal::equip_cost(g, e) else { continue };
        if crate::engine::values::stopped(g, name_of(g, e)) {
            continue;
        }
        if g.perm(e).attached.is_some_and(|h| live(g, h) && atk.contains(&h)) {
            continue; // already on an attacker: leave it
        }
        let gain = equip_gain(g, e);
        let Some(t) =
            max_by(&unbl.iter().copied().filter(|&t| g.perm(e).attached != Some(t)).collect::<Vec<_>>(), |t| {
                holder_score(g, t)
            })
        else {
            continue;
        };
        let cost = equip_cost(g, p, e, t, base);
        let full = equip_cost_full(g, p, e, t, base);
        let ok = if cost == 0 { gain > 0.0 } else { cost <= 2 && gain >= 2.0 && can_pay(g, p, cost, "", false) };
        if !ok {
            continue;
        }
        let v = gain + if cost == 0 { 0.3 * full as f64 } else { 0.0 };
        if best.is_none_or(|b| v > b.0) {
            best = Some((v, e, t, cost));
        }
    }
    best.map(|b| (b.1, b.2, b.3))
}

/// once blockers are declared (the attacker's side of the `blocks` event): with Forge Anew out, equip abilities can be
/// activated now, so move Equipment onto an unblocked attacker
fn forge_blocks(
    g: &mut Game,
    src: Src,
    p: PlayerId,
    atk: &[PermId],
    _d: PlayerId,
    assign: &mut Vec<(PermId, PermId)>,
) -> Res {
    if owner(g, src) != p || !live(g, src) || !forge_instant(g, p) || crate::human::is_human(g, p) {
        return Ok(());
    }
    let atk: Vec<PermId> = atk.iter().copied().filter(|&a| live(g, a) && owner(g, a) == p).collect();
    let unbl: Vec<PermId> =
        atk.iter().copied().filter(|&a| g.is_creature(a) && !assign.iter().any(|x| x.0 == a)).collect();
    for _ in 0..4 {
        if unbl.is_empty() {
            break;
        }
        let Some((e, t, n)) = forge_move(g, p, &unbl, &atk) else { break };
        if !crate::dsl::equip(g, p, e, t, n)? {
            break;
        }
    }
    Ok(())
}

/// cast it for the Equipment it returns; later, for the free equip and the instant-speed moves once there is
/// Equipment to move
fn forge_prio(g: &Game, p: PlayerId, _c: CardId) -> i32 {
    if g.player(p).gy.iter().any(|&c| is_equipment_card(g, c)) {
        68
    } else if my_equipment(g, p).len() >= 2 && creatures_out(g, p) > 0 {
        45
    } else {
        0
    }
}

pub fn register_gaps(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    let c = r.card(db, JUDGMENT)?;
    c.resolve = Some(judgment_resolve);
    c.hand_defend = Some(judgment_defend);
    c.prio = Some(|_, _, _| 0); // a response only (`judgment_defend`, `judgment_respond`)
    let c = r.card(db, FORGE_ANEW)?;
    c.etb = Some(forge_etb);
    c.blocks = Some(forge_blocks);
    c.prio = Some(forge_prio);
    Ok(())
}

/// a spell aimed at a player's face that holds Judgment of Alexander and could answer it: the spell gets a round of
/// priority even when nobody else would answer it (`cast::cast_card`)
pub fn judgment_watch(g: &Game, ctx: &crate::state::Ctx) -> bool {
    ctx.face.is_some_and(|q| !g.humans.any() && !judgment_up(g, q) && judgment_in_hand(g, q).is_some())
}
