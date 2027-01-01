//! The outside decks' AI (Python's `ai/pool_ai.py`, and `cardimpl.spell_importance`): a cast priority built from
//! card tags, per-deck configuration (`plans`), protection and wipe answers from a table of protectors, generic plays
//! (equip, Skullclamp, Deadly Dispute, reanimation, X spells) and attack rules.

use super::brain::Situation;
use super::{Style, decks, plans, prereq};
use crate::cards::Types;
use crate::engine::cast::{LIKELY_IMP, WIN_IMP, castable, casts_this_turn, discard_worst, sac_fodder};
use crate::engine::combat::can_block;
use crate::engine::life::check_state;
use crate::engine::mana::{
    can_pay, can_pay_price, can_pay_spell, cost_of, pay, pay_price, pay_spell, total_mana_spell,
};
use crate::engine::removal::{apply_removal, legal_targets};
use crate::engine::repl;
use crate::engine::reserve;
use crate::engine::values::{commander_out, epow, etgh, find, has_type, pval, stopped, untargetable};
use crate::engine::zones::{Enter, die, draw, enter, leave, max_by, min_by, searchable, teferis_protection};
use crate::flow::Res;
use crate::hooks::{Action, Event, Opt};
use crate::ids::{CardId, PermId, PlayerId};
use crate::pysum::PySum;
use crate::satsum::SatSum;
use crate::state::{Ctx, Game};
use crate::sym::Sym;
use crate::tag::Tag;
use std::cell::Cell;

pub const DEFAULT_STYLE: Style = Style { temp: 1.0, aggression: 0.6, caution: 0.5 };

// ------------------------------------------------------------------ cast priority
thread_local! {
    /// valuing a tutor as another tutor's target: no recursion (pool_ai._TUTOR_DEPTH)
    static TUTOR_DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// pool_ai.tutor_prio: high when the deck's wish list or a missing combo piece is in the library, otherwise by the
/// impact of the best card it would find; lower with a full hand, and not when its life cost would leave you exposed
pub fn tutor_prio(g: &Game, p: PlayerId, kind: &str, life: i32) -> i32 {
    if TUTOR_DEPTH.get() > 0 {
        return 45;
    }
    if life > 0 && g.player(p).life - life < 6 {
        return 0; // Vampiric Tutor / Imperial Seal: 2 life is a real cost only near death
    }
    let resolved = decks::tut_kind(g, p, kind); // Ringsight: the colours of p's legendary creatures
    let kind = match resolved.as_str() {
        "is" | "art" | "perm" | "ubr" | "cre2" | "cre" | "ench" | "ae" => kind, // --- ai-fix: B: "ae"
        k if k.starts_with("col:") => k,
        _ => "any",
    };
    TUTOR_DEPTH.set(TUTOR_DEPTH.get() + 1);
    let v = if tutor_pick(g, p, |c| decks::tutor_ok(g, kind, c)).is_some() {
        Some(72.0)
    } else {
        let cands: Vec<CardId> =
            searchable(g, p).into_iter().filter(|&c| decks::tutor_ok(g, kind, c) && !g.db.get(c).land).collect();
        if cands.is_empty() {
            None
        } else {
            let best = cands.iter().map(|&c| decks::tutor_value(g, p, c)).fold(f64::NEG_INFINITY, f64::max);
            Some(25.0 + (best / 2.5).min(40.0))
        }
    };
    TUTOR_DEPTH.set(TUTOR_DEPTH.get() - 1);
    let Some(mut v) = v else { return 0 };
    if g.player(p).hand.len() >= 7 {
        v -= 10.0;
    }
    v as i32
}

// --- ai-fix: B
/// the tutor kind (`decks::tutor_ok`) a spell's own search names, when its ability language restricts it: Enlightened
/// Tutor is tagged `tut=any` but searches for an artifact or enchantment ("ae"), so it was scored for finding Thassa's
/// Oracle. None: no restricted search (the `tut` tag stands).
pub fn search_kind(g: &Game, c: CardId) -> Option<&'static str> {
    use crate::dsl::model::Ability;
    g.db.get(c).abilities.iter().find_map(|a| match a {
        Ability::Spell { effects } => {
            effects.iter().filter(|e| e.kind == "search").find_map(|e| match e.filter.as_ref()?.kind.as_deref()? {
                "ae" => Some("ae"),
                "artifact" => Some("art"),
                "enchantment" => Some("ench"),
                "creature" => Some("cre"),
                "instant_or_sorcery" => Some("is"),
                _ => None,
            })
        }
        _ => None,
    })
}

fn creatures_of(g: &Game, p: PlayerId) -> usize {
    g.player(p).perms.iter().filter(|&&m| g.is_creature(m)).count()
}

/// pool_ai.generic_prio: a 0-90 cast priority from what the card is tagged to do. 0: not cast proactively (held
/// interaction, or no tags: the heuristic AI then falls back to the ability language's value estimate).
pub fn generic_prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    let v = generic_prio_base(g, p, c);
    // --- plan-files-3: a plan's `prio_add` rules on top of a priority above 0 (no rule: unchanged)
    if v > 0 { v + super::plan_data::prio_add(g, p, c) as i32 } else { v }
}

fn generic_prio_base(g: &Game, p: PlayerId, c: CardId) -> i32 {
    let pl = g.player(p);
    let d = g.db.get(c);
    let t = &d.tags;
    let cfg = plans::config(pl.key);
    if let Some(&(_, v)) = cfg.key_cards.iter().find(|x| *x.0 == *d.name) {
        return v;
    }
    if let Some(f) = cfg.prio_fn
        && let Some(r) = f(g, p, c)
    {
        return r;
    }
    // --- c1b-engines: Timetwister is a wheel like Wheel of Fortune and Windfall: a Tier 6 deck casts it by their rule
    // (a small or stuck hand, no combo piece in it), not whenever the 46 for any draw spell beats "stop"
    if &*d.name == "Timetwister" && crate::impls::t6_plans::is_t6(g, p) {
        return crate::impls::partials::wheel_prio(g, p, c);
    }
    let imp = g.registry.get(c);
    if let Some(f) = imp.and_then(|i| i.prio) {
        return f(g, p, c);
    }
    if pl.is_commander(c) {
        let dflt = if imp.is_some_and(|i| i.live()) { 85 } else { 75 }; // an engine commander comes first
        let cheaper_first = if pl.cmd2.is_some() { d.cmc as i32 } else { 0 }; // two commanders: the cheaper first
        return if pl.turns >= cfg.cmd_turn.unwrap_or(2) {
            40.max(cfg.cmd_prio.unwrap_or(dflt) - 3 * pl.tax_of(c) as i32) - cheaper_first
        } else {
            0
        };
    }
    if t.has(Tag::Breach) && !d.creature && !crate::impls::t6_plans::is_t6(g, p) {
        // --- generic-paths: Underworld Breach once a graveyard card can be escaped with the mana left (the kraum
        // seat's rule; Kefka's hand AI had its own): it is sacrificed at the end step, so never for nothing
        return crate::impls::tymna_partners::breach_prio(g, p);
    }
    // --- t5-hold-b: Garruk's Uprising draws a card for each creature of power 4 or more that enters (and when it
    // does, if one is out): cast it with one out (the draw is immediate), or with two in hand to come (before them).
    // The derived worth could not see the engine, and it sat in Miirym's hand for eight turns with 14 mana spare.
    if t.has(Tag::Uprising) && !d.creature {
        let big = |m: &PermId| g.is_creature(*m) && !g.perm(*m).phased && epow(g, *m) >= 4;
        let coming =
            pl.hand.iter().filter(|&&x| !g.db.get(x).land && g.db.get(x).creature && g.db.get(x).pow >= 4).count();
        return if pl.perms.iter().any(big) {
            60
        } else if coming >= 2 {
            50
        } else {
            0
        };
    }
    if super::values::on(g, p) {
        return derived_prio(g, p, c); // --- phase4-values
    }
    if d.perm {
        let ci = crate::cardcode::combo_imp(g, p, c);
        if ci >= 7.0 {
            return (50.0 + 4.0 * ci) as i32; // a combo piece first (Grim Monolith with Power Artifact)
        }
    }
    if t.has(Tag::Chromemox) {
        // before 'rock': its imprint decides
        let spare = pl
            .hand
            .iter()
            .filter(|&&x| {
                let xd = g.db.get(x);
                !xd.land && !xd.types.has(Types::ARTIFACT) && xd.pips.chars().any(|ch| pl.ident.has(ch))
            })
            .count();
        let need = if crate::impls::t6_plans::is_t6(g, p) && g.active == Some(p) && pl.turns <= 3 { 1 } else { 2 }; // Tier 6 speed: one spare card is enough early, on your own turn
        return if spare >= need { plans::ramp_prio(g, p, c, 1) } else { 0 };
    }
    if t.has(Tag::Moxd) {
        // Mox Diamond: needs a land to discard (it carries rock=1:A too, so this check comes first)
        let n = pl.hand.iter().filter(|&&x| g.db.get(x).land).count();
        // Tier 6: enough lands (hand plus battlefield) that the discard doesn't starve the deck (Settings::t6_moxd_lands,
        // a knob: 3 keeps two after the discard)
        let bf = pl.lands.len();
        if crate::impls::t6_plans::is_t6(g, p) && n + bf < g.settings.t6_moxd_lands {
            return 0;
        }
        return if n >= 2 || (n >= 1 && pl.land_turn == pl.turns as i32) { plans::ramp_prio(g, p, c, 1) } else { 0 };
    }
    if let Some(r) = t.str(Tag::Rock)
        && r.split(':').next().and_then(|x| x.parse::<i32>().ok()).unwrap_or(0) >= 2
        && d.cmc <= 1
    {
        return 88; // Sol Ring, Mana Vault: always
    }
    if t.has(Tag::Grim) {
        return plans::ramp_prio(g, p, c, 3); // Grim Monolith: three now, {4} to untap
    }
    if t.has(Tag::Rock) || t.has(Tag::Dork) || t.has(Tag::Lr) || t.has(Tag::Fastmana) {
        return if pl.turns <= 5 { 85 } else { 38 };
    }
    if t.str(Tag::Prot) == Some("boots") || t.has(Tag::Cloak) {
        return if creatures_of(g, p) > 0 { 45 } else { 25 };
    }
    if let Some(rk) = t.str(Tag::Rem)
        && t.has(Tag::Etb)
        && d.perm
    {
        // a creature or enchantment with an enters removal
        let tg = legal_targets(g, p, rk, t.str(Tag::Tgt).unwrap_or("c"), t.has(Tag::Mv4), Some(c));
        let best = tg.iter().map(|&m| pval(g, m)).fold(0.0, f64::max);
        return if best >= 2.0 {
            45 + (6.0 * best).min(30.0) as i32
        } else if d.creature {
            35
        } else {
            0
        };
    }
    if t.has(Tag::Ctr) || t.has(Tag::Rem) || t.has(Tag::Wipe) || t.has(Tag::Prot) {
        return 0; // held / cast by the response logic
    }
    const SPECIAL: [Tag; 6] = [Tag::Rean, Tag::Fill, Tag::Yawg, Tag::Avarice, Tag::Mastery, Tag::Crackle];
    if SPECIAL.iter().any(|&k| t.has(k)) && !d.has_dsl() && !d.creature {
        return 0;
    }
    if t.has(Tag::Tokx) {
        return if total_mana_spell(g, p, c, false) >= 5 { 50 } else { 0 };
    }
    if t.has(Tag::Tithe) {
        return crate::cardcode::tithe_prio(g, p, c); // Smothering Tithe: from the Treasures it will make
    }
    if t.has(Tag::Necro) {
        return decks::necro_prio(g, p, c);
    }
    if t.has(Tag::Rhystic) {
        return plans::rhystic_prio(g, p, c);
    }
    if t.has(Tag::Eng) {
        return 64;
    }
    if t.has(Tag::Seal) {
        return tutor_prio(g, p, "any", 2); // Vampiric Tutor / Imperial Seal
    }
    if t.has(Tag::Jeska) {
        return plans::jeska_prio(g, p, c);
    }
    if t.has(Tag::Intuition) || t.has(Tag::Gifts) {
        return tutor_prio(g, p, "any", 0);
    }
    if t.has(Tag::Adnaus) {
        return plans::adnaus_prio(g, p, c);
    }
    if t.has(Tag::Citadel) {
        return plans::citadel_prio(g, p, c);
    }
    if t.has(Tag::Agent) {
        return plans::agent_prio(g, p, c);
    }
    if t.has(Tag::Braids) {
        return plans::braids_prio(g, p, c);
    }
    if t.has(Tag::Birgi) {
        return 45;
    }
    if t.has(Tag::Rabble) {
        return 55;
    }
    if t.has(Tag::Stampede) {
        return if creatures_of(g, p) >= 6 { 55 } else { 0 };
    }
    if t.has(Tag::Drawcre) {
        return if creatures_of(g, p) >= 4 { 55 } else { 20 };
    }
    if t.has(Tag::Clamp) {
        return 55;
    }
    if t.has(Tag::Crusade) || t.has(Tag::Anth) || t.has(Tag::Warleader) {
        return 60;
    }
    const BOARD: [Tag; 9] = [
        Tag::Tokup,
        Tag::Tokatk,
        Tag::Tok,
        Tag::Spelltok,
        Tag::Ping,
        Tag::Kiln,
        Tag::Spelldraw,
        Tag::Drain,
        Tag::Bartist,
    ];
    if BOARD.iter().any(|&k| t.has(k)) {
        return 62;
    }
    if let Some(k) = t.str(Tag::Tut) {
        return tutor_prio(g, p, search_kind(g, c).unwrap_or(k), 0); // --- ai-fix: B: what it can really find
    }
    if t.has(Tag::Draw) && (d.instant || d.sorcery) {
        return 46;
    }
    if t.has(Tag::Draw) {
        return 52;
    }
    if t.has(Tag::Treas) || t.has(Tag::Mktok) || t.has(Tag::Drainetb) || t.has(Tag::Edictetb) {
        return 50;
    }
    if t.has(Tag::Xtutor) {
        return 0; // its own priority decides (X spells)
    }
    if t.has(Tag::Aura) {
        // an Aura needs a creature to go on
        if !pl.perms.iter().any(|&m| g.is_creature(m) && !g.perm(m).phased) {
            return 0;
        }
        return cfg.aura_prio.unwrap_or(55);
    }
    if t.has(Tag::Threedreams) {
        return 60;
    }
    if t.has(Tag::Explore) {
        return if pl.hand.iter().any(|&x| x != c && g.db.get(x).land) { 50 } else { 30 };
    }
    if t.has(Tag::Loam) {
        return if pl.gy.iter().filter(|&&x| g.db.get(x).land).count() >= 2 { 45 } else { 0 };
    }
    if t.has(Tag::Rishkar) {
        let big = pl.perms.iter().filter(|&&m| g.is_creature(m)).map(|&m| epow(g, m)).max().unwrap_or(0);
        return if big >= 4 { 55 } else { 0 };
    }
    if t.has(Tag::Krasis) || t.has(Tag::Combatspell) {
        return 0; // cast by special_options with X / its own priority
    }
    if t.has(Tag::Fable) {
        return 58;
    }
    if d.perm {
        let ci = crate::cardcode::combo_imp(g, p, c);
        if ci >= 7.0 {
            return (50.0 + 4.0 * ci) as i32; // before the creature rule (Mikaeus, Kiki-Jiki, Felidar)
        }
    }
    if d.creature {
        return 42 + (2 * d.pow).min(16) + if t.has(Tag::Fly) { 4 } else { 0 };
    }
    if d.perm
        && let Some(h) = imp.filter(|i| i.live())
    {
        if h.attack_tax.is_some() || h.attack_cap.is_some() {
            // pillowfort: worth what it keeps off you
            let power: i32 = g
                .opps(p)
                .flat_map(|q| g.player(q).perms.iter().copied())
                .filter(|&m| g.is_creature(m) && !g.perm(m).phased)
                .map(|m| epow(g, m))
                .sum();
            let n = g.opps(p).count().max(1) as f64;
            return 45 + ((1.5 * power as f64 / n) as i32).min(25);
        }
        if (h.cost.is_some() || h.can_cast.is_some() || h.min_cost.is_some()) && !d.creature {
            return if pl.turns <= 5 { 68 } else { 52 }; // stax: best early
        }
        return cfg.hooked_prio.unwrap_or(55);
    }
    if d.perm && d.abilities.iter().any(|a| a.static_kind() == Some("cost")) {
        // a compiled cost change (the Medallions; their cost hooks went in Phase 2): ranked as the hook was
        return if pl.turns <= 5 { 68 } else { 52 };
    }
    if d.perm && crate::cardcode::is_sac_outlet(&d.name) {
        return 50; // sacrifice outlets (Goblin Bombardment ...)
    }
    if d.perm {
        let ci = crate::cardcode::combo_imp(g, p, c);
        if ci > 0.0 {
            return (50.0 + 4.0 * ci) as i32; // a combo piece: 9 = completes it, 7 = one short
        }
        if crate::cardcode::is_combo_piece(g, c) {
            return 48;
        }
    }
    if t.str(Tag::Prot) == Some("boots") || t.has(Tag::Sac) {
        return 40;
    }
    0 // compiled abilities: the interpreter's value decides; combat tricks: no proactive value
}

// --- phase4-values
/// `generic_prio` on derived values (`ai/values.rs`): the card rules that are code (preconditions, a card's own
/// timing, held interaction, combo roles) stay; the table's fixed numbers are replaced by the worth the card's
/// abilities give now
pub fn derived_prio(g: &Game, p: PlayerId, c: CardId) -> i32 {
    let pl = g.player(p);
    let d = g.db.get(c);
    let t = &d.tags;
    let cfg = plans::config(pl.key);
    let derived = || super::values::cast_prio(g, p, c);
    let ci = if d.perm { crate::cardcode::combo_imp(g, p, c) } else { 0.0 };
    if ci >= 7.0 {
        return (50.0 + 4.0 * ci) as i32;
    }
    if t.has(Tag::Chromemox) {
        let spare = pl
            .hand
            .iter()
            .filter(|&&x| {
                let xd = g.db.get(x);
                !xd.land && !xd.types.has(Types::ARTIFACT) && xd.pips.chars().any(|ch| pl.ident.has(ch))
            })
            .count();
        return if spare >= 2 { plans::ramp_prio(g, p, c, 1) } else { 0 };
    }
    if t.has(Tag::Moxd) {
        let n = pl.hand.iter().filter(|&&x| g.db.get(x).land).count();
        return if n >= 2 || (n >= 1 && pl.land_turn == pl.turns as i32) { plans::ramp_prio(g, p, c, 1) } else { 0 };
    }
    if t.has(Tag::Grim) {
        return plans::ramp_prio(g, p, c, 3);
    }
    let etb_removal = t.has(Tag::Rem) && t.has(Tag::Etb) && d.perm;
    let held = t.has(Tag::Ctr) || t.has(Tag::Rem) || t.has(Tag::Wipe) || t.str(Tag::Prot).is_some_and(|s| s != "boots");
    if !etb_removal && held {
        return 0; // held / cast by the response logic
    }
    const SPECIAL: [Tag; 6] = [Tag::Rean, Tag::Fill, Tag::Yawg, Tag::Avarice, Tag::Mastery, Tag::Crackle];
    if SPECIAL.iter().any(|&k| t.has(k)) && !d.has_dsl() && !d.creature {
        return 0;
    }
    // a card's own preconditions and timing (code, not table rows)
    if (t.has(Tag::Tokx) && total_mana_spell(g, p, c, false) < 5)
        || (t.has(Tag::Stampede) && creatures_of(g, p) < 6)
        || (t.has(Tag::Loam) && pl.gy.iter().filter(|&&x| g.db.get(x).land).count() < 2)
        || (t.has(Tag::Rishkar)
            && pl.perms.iter().filter(|&&m| g.is_creature(m)).map(|&m| epow(g, m)).max().unwrap_or(0) < 4)
        || t.has(Tag::Xtutor)
        || t.has(Tag::Krasis)
        || t.has(Tag::Combatspell)
    {
        return 0;
    }
    if t.has(Tag::Tithe) {
        return crate::cardcode::tithe_prio(g, p, c);
    }
    if t.has(Tag::Necro) {
        return decks::necro_prio(g, p, c);
    }
    if t.has(Tag::Rhystic) {
        return plans::rhystic_prio(g, p, c);
    }
    if t.has(Tag::Seal) {
        return tutor_prio(g, p, "any", 2);
    }
    if t.has(Tag::Jeska) {
        return plans::jeska_prio(g, p, c);
    }
    if t.has(Tag::Intuition) || t.has(Tag::Gifts) {
        return tutor_prio(g, p, "any", 0);
    }
    if t.has(Tag::Adnaus) {
        return plans::adnaus_prio(g, p, c);
    }
    if t.has(Tag::Citadel) {
        return plans::citadel_prio(g, p, c);
    }
    if t.has(Tag::Agent) {
        return plans::agent_prio(g, p, c);
    }
    if t.has(Tag::Braids) {
        return plans::braids_prio(g, p, c);
    }
    if let Some(k) = t.str(Tag::Tut) {
        return tutor_prio(g, p, search_kind(g, c).unwrap_or(k), 0);
    }
    if t.has(Tag::Aura) {
        if !pl.perms.iter().any(|&m| g.is_creature(m) && !g.perm(m).phased) {
            return 0;
        }
        if let Some(v) = cfg.aura_prio {
            return v; // the plan file's knob
        }
    }
    if ci > 0.0 {
        return derived().max((50.0 + 4.0 * ci) as i32); // a combo piece: 9 = completes it, 7 = one short
    }
    if d.perm && crate::cardcode::is_combo_piece(g, c) {
        return derived().max(48);
    }
    if d.perm
        && !d.creature
        && g.registry.get(c).is_some_and(|i| i.live())
        && let Some(v) = cfg.hooked_prio
    {
        return v; // the plan file's knob
    }
    derived()
}

// ------------------------------------------------------------------ what opponents think of a card
/// cardimpl._threat_value: what removing a permanent of card c is worth beyond its tags, fixed per card: card code
/// that taxes attacks, locks or runs an engine, and compiled abilities
pub fn card_threat_value(g: &Game, c: CardId) -> f64 {
    let imp = g.registry.get(c);
    if let Some(v) = imp.and_then(|i| i.pval) {
        return v;
    }
    let mut v: f64 = 0.0;
    if let Some(h) = imp {
        if h.attack_tax.is_some() || h.attack_cap.is_some() {
            v = v.max(4.5);
        }
        const LOCK: [Event; 6] =
            [Event::Cost, Event::CanCast, Event::MinCost, Event::Uncounterable, Event::NoLifegain, Event::NoGraveyard];
        if LOCK.iter().any(|&e| h.handles(e)) {
            v = v.max(5.0);
        }
        // cardimpl.ENGINE_EVENTS
        const ENGINE: [Event; 18] = [
            Event::Options,
            Event::Cast,
            Event::Dies,
            Event::Etb,
            Event::Attack,
            Event::Upkeep,
            Event::EndStep,
            Event::Landfall,
            Event::Draw,
            Event::Sacrifice,
            Event::CombatDamage,
            Event::TriggerCopies,
            Event::ExtraLands,
            Event::LandMana,
            Event::GrantKw,
            Event::Discard,
            Event::DiscardBatch,
            Event::LandGy,
        ];
        if ENGINE.iter().any(|&e| h.handles(e)) {
            v = v.max(3.0);
        }
    }
    let d = g.db.get(c);
    if d.has_dsl() && !d.creature {
        use crate::dsl::model::Ability;
        let n: f64 = d
            .abilities
            .iter()
            .filter(|a| a.static_kind() != Some("note"))
            .map(|a| match a {
                Ability::Triggered { .. } | Ability::Static { .. } | Ability::Replacement { .. } => 1.5,
                Ability::Activated { .. } => 1.0,
                _ => 0.0,
            })
            .sum();
        v = v.max(6.0f64.min(1.0 + n));
    }
    v
}

/// cardimpl.spell_importance: how much opponents want to counter spell c by what it does (0-9; 6-7 is the usual
/// threshold). A spell that wins or very likely wins is raised above this by `win_danger`.
pub fn spell_importance(g: &Game, p: PlayerId, c: CardId) -> f64 {
    let imp = g.registry.get(c);
    if let Some(f) = imp.and_then(|i| i.spell_imp) {
        return f(g, p, c);
    }
    let d = g.db.get(c);
    let mut v: f64 = 0.0;
    if d.perm {
        v = (d.bomb as f64).max(card_threat_value(g, c) + 1.0);
        if d.creature {
            v = v.max(0.9 * d.pow as f64 + if d.tag(Tag::Fly) { 1.0 } else { 0.0 } - 0.5);
        }
        if c == g.player(p).cmd {
            v = (v + 1.0).max(6.0);
        }
    } else {
        let t = &d.tags;
        if t.has(Tag::Tut) || t.has(Tag::Seal) {
            v = 5.0;
        }
        if let Some(n) = t.int(Tag::Draw) {
            v = v.max(if n > 0 { 1.5 * n as f64 } else { 3.0 });
        }
        if imp.is_some_and(|i| i.resolve.is_some()) {
            v = v.max(4.0);
        }
    }
    v.min(9.0)
}

/// How close spell c of p's, cast with `ctx`, comes to winning, read from public information only (the board,
/// graveyards, library sizes, life totals, hand sizes, the stack, the storm count, the decklist's known combos; never
/// what is in a hand or a library). `WIN_IMP`: it wins as it resolves. `LIKELY_IMP`: it very likely wins from what is
/// visible. 0: neither, or the win cannot happen as the board stands (`ai::prereq`); the spell keeps its ordinary value.
pub fn win_danger(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> f64 {
    win_threat(g, p, c, ctx).0
}

/// `win_danger` with the opponents it would take out: a "win the game" takes all of them or, past a Platinum Angel or an
/// Angel's Grace of an opponent's, none; damage, life loss and mill take those they can reach who can lose. (0, none)
/// when it takes out nobody
pub(crate) fn win_threat(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> (f64, Vec<PlayerId>) {
    let (danger, reach) = if_nothing_stops_the_win(g, p, c, ctx);
    if danger > 0.0 && !reach.is_empty() { (danger, reach) } else { (0.0, vec![]) }
}

fn if_nothing_stops_the_win(g: &Game, p: PlayerId, c: CardId, ctx: &Ctx) -> (f64, Vec<PlayerId>) {
    use crate::impls::combos::{Kill, can_kill, targets};
    use crate::impls::line_check as check;
    let d = g.db.get(c);
    let pl = g.player(p);
    let lib = pl.library.len();
    let labman = repl::labman(g, p);
    // in the graveyard, or a permanent that is there and has its abilities
    let visible =
        |name: &str| pl.gy.iter().any(|&x| &*g.db.get(x).name == name) || prereq::live_perm(g, p, name).is_some();
    let led = "Lion's Eye Diamond";
    let locked = || g.db.id(led).is_some_and(|c| crate::impls::rules::card_ability_locked(g, p, c));
    let diamond = || visible(led) && !stopped(g, led) && !locked();
    let escapes = || check::graveyard_works(g, p);
    // copies the storm count gives a spell being cast (this cast is already counted)
    let storm = || (g.players.iter().map(|q| casts_this_turn(g, q.id)).sum::<i32>() - 1).max(0);
    let who = |f: &dyn Fn(PlayerId) -> bool| check::opps_where(g, p, f);
    let can_lose = || who(&|q| check::can_lose(g, q));
    let outright = || check::outright(g, p).who;
    let win_if = |yes: bool| if yes { (WIN_IMP, outright()) } else { (0.0, vec![]) };
    let kills = |reach: Vec<PlayerId>| (WIN_IMP, reach);
    let wins = match &*d.name {
        // its trigger looks at as many cards as p's devotion to blue, its own {U}{U} included
        "Thassa's Oracle" => win_if(prereq::etb_fires(g, p) && crate::impls::rules2::devotion(g, p, 'U') + 2 >= lib),
        "Laboratory Maniac" if lib == 0 => (prereq::draw_win(g, p), outright()),
        // +1: target player (p) mills two, then p draws a card
        "Jace, Wielder of Mysteries" if lib <= 2 => {
            let now = !stopped(g, &d.name) && g.active == Some(p) && prereq::draw_cap(g, p, 1) > 0;
            let v = if now {
                WIN_IMP
            } else if prereq::draw_step_ahead(g, p) {
                LIKELY_IMP
            } else {
                0.0
            };
            (v, outright())
        }
        // they empty the library: a win with the draw already replaced or a Doom ready, with the Oracle's trigger still
        // to come, or with a Laboratory Maniac and a draw
        "Demonic Consultation" | "Tainted Pact" => {
            if pl.lib_win_pending > 0
                || crate::impls::library_out::doom_ready(g, p).is_some()
                || prereq::oracle_pending(g, p)
            {
                win_if(true)
            } else if labman {
                (prereq::draw_win(g, p), outright())
            } else {
                (0.0, vec![])
            }
        }
        // the copies are divided among the players as their controller likes
        "Grapeshot" => {
            kills(who(&|q| targets(g, p, q) && can_kill(g, p, q, Kill::Damage) && g.player(q).life <= storm() + 1))
        }
        // each opponent can spare as many nonland permanents and cards as they have
        "Torment of Hailfire" => kills(who(&|q| {
            let o = g.player(q);
            let spare = (o.perms.len() + o.hand.len()) as i32;
            can_kill(g, p, q, Kill::LifeLoss) && o.life <= 3 * (ctx.x - spare).max(0)
        })),
        _ => win_if(labman && prereq::draw_cap(g, p, prereq::draws_of(g, c)) > lib as u32),
    };
    if wins.0 > 0.0 && !wins.1.is_empty() {
        return wins;
    }
    let likely = match &*d.name {
        // it halves their life (rounded up) and searches: not at 1 life, not into an Opposition Agent
        "Doomsday" if (pl.life >= 2 || crate::impls::t0_giada::cant_lose(g, p)) && !prereq::search_stolen(g, p) => {
            outright()
        }
        "Final Fortune" | "Last Chance" | "Chance for Glory" | "Temporal Mastery" | "Temporal Trespass" => can_lose(),
        "Ad Nauseam" if lib > 0 => outright(),
        "Intuition" if crate::impls::t6_plans::is_t6(g, p) && lib > 0 && !prereq::search_stolen(g, p) => outright(),
        "Finale of Devastation" if ctx.x >= 10 && prereq::finale_has_creatures(g, p) => check::swung(g, p).who,
        "Brain Freeze" => {
            // three cards a copy, the copies divided among the players
            let copies = storm() + 1;
            if escapes() && visible("Underworld Breach") && diamond() {
                check::milled(g, p).who
            } else {
                who(&|q| check::can_lose(g, q) && targets(g, p, q) && g.player(q).library.len() as i32 <= 3 * copies)
            }
        }
        "Lion's Eye Diamond" if escapes() && visible("Underworld Breach") && visible("Brain Freeze") => {
            check::milled(g, p).who
        }
        // the escapes: a Diamond or a Freeze everyone sees, or a graveyard full enough to pay for them
        _ if d.tag(Tag::Breach)
            && escapes()
            && (diamond() || visible("Brain Freeze") || pl.gy.len() >= FULL_GRAVEYARD) =>
        {
            can_lose()
        }
        _ => vec![],
    };
    if !likely.is_empty() {
        return (LIKELY_IMP, likely);
    }
    // a Breach whose pieces nobody sees: a player assumes what that commander's deck plays
    if d.tag(Tag::Breach)
        && escapes()
        && pl.gy.len() >= 3
        && crate::impls::combos::deck_has_line(g, p, "Underworld Breach")
    {
        return (7.0, can_lose());
    }
    // Intuition is a tutor to anyone else
    if &*d.name == "Intuition" { (5.0, outright()) } else { (0.0, vec![]) }
}

/// graveyard cards that pay for several escapes (three each)
const FULL_GRAVEYARD: usize = 10;

// ------------------------------------------------------------------ tutors
/// pool_ai.tutor_pick: the deck's wish list first (combo pieces it's missing): the first one it may find that isn't
/// in hand or on the battlefield; None: the caller falls back to priority
pub fn tutor_pick(g: &Game, p: PlayerId, ok: impl Fn(CardId) -> bool) -> Option<CardId> {
    let names: Vec<CardId> = searchable(g, p).into_iter().filter(|&c| ok(c)).collect();
    let pl = g.player(p);
    let top = crate::engine::tutors::known_top(g, p); // --- ai-fix: B: a card p put on top itself is on its way
    let have =
        |c: CardId| pl.hand.contains(&c) || pl.perms.iter().any(|&m| g.perm(m).cd == Some(c)) || top.contains(&c);
    plans::wish_raw(g, p).into_iter().find(|&w| names.contains(&w) && !have(w))
}

// ------------------------------------------------------------------ generic plays
/// equip costs of the protection Equipment the outside decks play
const EQUIP_COST: [(&str, u32); 3] = [("Lightning Greaves", 0), ("Swiftfoot Boots", 1), ("Whispersilk Cloak", 2)];

fn can_pay_any(g: &Game, p: PlayerId, c: CardId) -> bool {
    let (cg, cp) = cost_of(g, p, c).parts();
    can_pay_price(g, p, c, cg, &cp, false) && castable(g, p, c, "hand")
}

/// what p pays to equip the protection Equipment `e` (printed `base`): the Aura's {2} off, never under {1}; {0} stays {0}
fn protection_equip_cost(g: &Game, p: PlayerId, e: PermId, base: u32) -> u32 {
    crate::impls::t45_urza_yawgmoth::act_cost(g, p, e, base, 0)
}

/// pool_ai.special_options: generic activated plays for outside decks: equip Boots / Greaves / Cloak, Skullclamp,
/// special spells, and the card code's own (adventures, evoke, aristocrats, Food, miracles, incubate)
pub fn special_options(g: &mut Game, p: PlayerId, s: &Situation, post: Option<bool>) -> Res<Vec<Opt>> {
    let mut o = spell_options(g, p, s, post);
    o.extend(crate::cardcode::pool_card_options(g, p, post)?);
    let Some(_post) = post else {
        if crate::cardcode::aid_active(g, p) {
            // Sigarda's Aid: Auras at instant speed
            let any_cr = g.player(p).perms.iter().any(|&m| g.is_creature(m));
            for c in g.player(p).hand.clone() {
                // an Aura whose host is a target (Power Artifact) needs a legal one, a creature or not; any other needs a creature
                let host = if crate::impls::common::cast_target_spec(g, c).is_some() {
                    crate::impls::common::cast_host_available(g, p, c)
                } else {
                    any_cr
                };
                if g.db.get(c).has_subtype("aura") && can_pay_any(g, p, c) && host {
                    o.push(Opt {
                        utility: 2.0,
                        label: format!("{} (flash)", g.db.get(c).name),
                        act: Some(Action::Cast { card: c, zone: None }),
                    });
                }
            }
        }
        return Ok(o); // end-of-turn window: nothing below is instant speed
    };
    let post = post.unwrap();
    for e in g.player(p).perms.clone() {
        let x = g.perm(e);
        let Some(cd) = x.cd else { continue };
        if x.phased {
            continue;
        }
        let Some(&(_, base)) = EQUIP_COST.iter().find(|y| *y.0 == *g.db.get(cd).name) else { continue };
        if x.attached.is_some_and(|a| g.perm(a).on_bf && g.perm(a).owner == p && !g.perm(a).phased) {
            continue;
        }
        let n = protection_equip_cost(g, p, e, base);
        if !can_pay(g, p, n, "", false) {
            continue;
        }
        let cr: Vec<PermId> = g
            .player(p)
            .perms
            .iter()
            .copied()
            .filter(|&m| {
                g.is_creature(m) && !g.perm(m).phased && !g.perm(m).noatk && crate::engine::stack::may_equip(g, p, e, m)
            })
            .collect();
        let Some(best) = max_by(&cr, |m| {
            let y = g.perm(m);
            y.is_cmd as i32 as f64 * 5.0 + pval(g, m) + if y.sick { 2.0 } else { 0.0 }
        }) else {
            continue;
        };
        let u = 2.0 + 0.4 * pval(g, best) + if g.perm(best).sick && !post { 1.5 } else { 0.0 } - 0.5 * n as f64;
        o.push(Opt {
            utility: u,
            label: format!("equip {}", g.db.get(cd).name),
            act: Some(Action::Plan { f: equip_protection, arg: pack(e, best, n) }),
        });
    }
    for e in find(g, p, Tag::Clamp) {
        o.extend(clamp_option(g, p, e, post));
    }
    Ok(o)
}

/// two permanents and a small number in one plan argument
fn pack(a: PermId, b: PermId, n: u32) -> i64 {
    (a.0 as i64) | ((b.0 as i64) << 24) | ((n as i64) << 48)
}

fn unpack(x: i64) -> (PermId, PermId, u32) {
    (PermId((x & 0xff_ffff) as u32), PermId(((x >> 24) & 0xff_ffff) as u32), (x >> 48) as u32)
}

fn equip_protection(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (e, best, n) = unpack(arg);
    // the cost again as it stands now (a Power Artifact may have come or gone since the option was made)
    let n = EQUIP_COST
        .iter()
        .find(|y| g.perm(e).cd.is_some_and(|cd| *y.0 == *g.db.get(cd).name))
        .map_or(n, |&(_, base)| protection_equip_cost(g, p, e, base));
    if !g.perm(best).on_bf || g.perm(best).owner != p || !can_pay(g, p, n, "", false) {
        return Ok(false);
    }
    if !crate::engine::stack::may_equip(g, p, e, best) {
        return Ok(false);
    }
    if !pay(g, p, n, "", false)?.ok() {
        return Ok(false);
    }
    let en = g.perm(e).name;
    crate::glog!(g, "  {} equips {} to {}", g.player(p).name, en, g.perm(best).name);
    crate::engine::stack::equip_ability(g, p, e, best)?;
    Ok(true)
}

/// is creature m worth more than the two cards its death would draw: a sacrifice outlet, a death payoff, or a piece
/// of one of p's catalogued lines
fn kept(g: &Game, p: PlayerId, m: PermId) -> bool {
    crate::impls::common::is_payoff(g, m)
        || crate::impls::common::is_sac_outlet(crate::impls::common::outlet_name(g, p, m))
        || crate::impls::combos::line_piece(g, p, m)
}

/// Skullclamp ("equipped creature gets +1/-1; whenever it dies, draw two cards; equip {1}"): onto a creature that dies
/// of it (toughness 1), or in the second main phase onto a Tombspawn the next end step destroys (Tombstone Stairwell);
/// else onto a cheap creature that will draw when it dies later. It stays on a creature about to die.
fn clamp_option(g: &Game, p: PlayerId, e: PermId, post: bool) -> Option<Opt> {
    let x = g.perm(e);
    if x.phased || stopped(g, x.name) || crate::cardcode::ability_locked(g, e, p) {
        return None;
    }
    // Rest in Peace (the creature is exiled) or Hushbringer (no trigger on a death): the clamp draws nothing; a Notion
    // Thief, Narset or Spirit of the Labyrinth: the cards are not p's to draw
    if crate::engine::repl::no_graveyard(g, p)
        || crate::engine::repl::hushed(g)
        || !crate::impls::combos::draws_freely(g, p)
    {
        return None;
    }
    let on = x.attached.filter(|&t| {
        let y = g.perm(t);
        y.on_bf && !y.phased && y.owner == p
    });
    let doomed =
        |m: PermId| post && crate::impls::marchesa::doomed(g, m) && !crate::engine::values::indestructible(g, m);
    if on.is_some_and(|t| crate::impls::marchesa::doomed(g, t)) {
        return None;
    }
    let cost = |m: PermId| crate::impls::cloud::equip_cost(g, p, e, m, 1);
    let cands: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| {
            // (a finality counter: the clamped creature is exiled, not dead, so the clamp draws nothing)
            g.is_creature(m)
                && !g.perm(m).phased
                && on != Some(m)
                && !crate::engine::zones::finality(g, m)
                && !untargetable(g, m)
                && crate::engine::stack::may_equip(g, p, e, m)
                && can_pay(g, p, cost(m), "", false)
                // (an X/1 whose presence is the point of the sacrifice engine, an outlet, a payoff or a piece of p's own
                // lines, is never clamped to death)
                && (etgh(g, m) != 1 || doomed(m) || !kept(g, p, m))
        })
        .collect();
    let cheap = |m: PermId| (g.perm(m).token || pval(g, m) < 3.0) && !g.perm(m).is_cmd;
    let mortal = |m: PermId| !crate::engine::values::indestructible(g, m);
    // (toughness 0 kills an indestructible creature too)
    let dies: Vec<PermId> = cands.iter().copied().filter(|&m| etgh(g, m) == 1 && cheap(m)).collect();
    let soon: Vec<PermId> = cands.iter().copied().filter(|&m| doomed(m)).collect();
    let (m, utility) = if let Some(m) = min_by(&soon, |x| pval(g, x)).or_else(|| min_by(&dies, |x| pval(g, x))) {
        (m, 4.0 - 0.3 * pval(g, m))
    } else if on.is_none() {
        let later: Vec<PermId> = cands.iter().copied().filter(|&m| cheap(m) && mortal(m)).collect();
        let m = min_by(&later, |x| pval(g, x))?;
        (m, 1.0)
    } else {
        return None;
    };
    Some(Opt { utility, label: "Skullclamp".into(), act: Some(Action::Plan { f: skullclamp, arg: pack(e, m, 0) }) })
}

fn skullclamp(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let (e, m, _) = unpack(arg);
    if !g.perm(e).on_bf || !g.perm(m).on_bf || g.perm(m).owner != p {
        return Ok(false);
    }
    let cost = crate::impls::cloud::equip_cost(g, p, e, m, 1);
    if !crate::dsl::equip(g, p, e, m, cost)? {
        return Ok(false);
    }
    check_state(g)?; // an X/1 dies of the -1
    Ok(true)
}

/// pool_ai.spell_options: hand-tagged spells whose casting logic lives in your decks' AI, made usable by outside
/// decks: Grisly Salvage, Deadly Dispute, reanimation, Hydroid Krasis, Primal Might, Return of the Wildspeaker
pub fn spell_options(g: &Game, p: PlayerId, s: &Situation, post: Option<bool>) -> Vec<Opt> {
    let mut o = vec![];
    let Some(post) = post else { return o };
    let pl = g.player(p);
    for &c in &pl.hand {
        let d = g.db.get(c);
        let t = &d.tags;
        let fill = t.str(Tag::Fill);
        let payable = || {
            castable(g, p, c, "hand") && {
                let (cg, cp) = cost_of(g, p, c).parts();
                can_pay_price(g, p, c, cg, &cp, false)
            }
        };
        if fill == Some("grisly")
            && payable()
            && (pl.lands.len() < 6
                || pl
                    .perms
                    .iter()
                    .any(|&m| g.perm(m).cd.is_some_and(|x| &*g.db.get(x).name == "Meren of Clan Nel Toth")))
        {
            o.push(Opt {
                utility: 2.5,
                label: d.name.to_string(),
                act: Some(Action::Plan { f: plain_cast, arg: c.0 as i64 }),
            });
        }
        if fill == Some("dispute") && payable() {
            let ok = dispute_fodder(g, p, c).is_some();
            if ok {
                o.push(Opt {
                    utility: 3.5,
                    label: d.name.to_string(),
                    act: Some(Action::Plan { f: dispute, arg: c.0 as i64 }),
                });
            }
        }
        if let Some(r) = t.str(Tag::Rean)
            && matches!(r, "animate" | "reanimate" | "evil" | "zombify")
            && payable()
            && !crate::impls::t45_winota::jailed(g)
        // --- Tiers 4/5 (winota): Soulless Jailer
        {
            let mut tg = decks::rean_targets(g, p, r);
            if r == "reanimate" {
                tg.retain(|x| pl.life - g.db.get(x.1).cmc as i32 >= 12);
            }
            if let Some(&(v, cd, src)) = tg.first() {
                o.push(Opt {
                    utility: v * 0.9 * (1.0 - 0.35 * s.ctr_risk),
                    label: format!("{} -> {}", d.name, g.db.get(cd).name),
                    act: Some(Action::Plan {
                        f: reanimate,
                        arg: (c.0 as i64)
                            | ((cd.0 as i64) << 16)
                            | ((src.0 as i64) << 32)
                            | (((v * 100.0) as i64) << 40),
                    }),
                });
            }
        }
        if t.has(Tag::Krasis) && castable(g, p, c, "hand") {
            // Hydroid Krasis: X = the most its cost allows
            let x = super::brain::max_x(g, p, c, 1, false);
            if x >= 4 {
                o.push(Opt {
                    utility: 1.0 + 0.6 * x as f64,
                    label: format!("Hydroid Krasis X={x}"),
                    act: Some(Action::Plan { f: krasis, arg: c.0 as i64 }),
                });
            }
        }
        if t.has(Tag::Primalmight) && castable(g, p, c, "hand") {
            // Primal Might: pump and fight
            let mine: Vec<PermId> =
                pl.perms.iter().copied().filter(|&m| g.is_creature(m) && !g.perm(m).phased).collect();
            let x = super::brain::max_x(g, p, c, 1, false);
            if let Some(me) = max_by(&mine, |m| epow(g, m) as f64)
                && x >= 1
            {
                let tg: Vec<PermId> = g
                    .opps(p)
                    .flat_map(|q| g.player(q).perms.iter().copied())
                    .filter(|&m| g.is_creature(m) && !untargetable(g, m) && etgh(g, m) <= epow(g, me) + x)
                    .collect();
                if let Some(foe) = max_by(&tg, |m| pval(g, m))
                    && pval(g, foe) >= 3.0
                {
                    o.push(Opt {
                        utility: pval(g, foe) - 2.5,
                        label: format!("Primal Might -> {}", g.perm(foe).name),
                        act: Some(Action::Plan {
                            f: primal_might,
                            arg: (c.0 as i64) | ((me.0 as i64) << 16) | ((foe.0 as i64) << 40),
                        }),
                    });
                }
            }
        }
        if t.has(Tag::Rotw) && payable() {
            // Return of the Wildspeaker
            let nh: Vec<PermId> = pl
                .perms
                .iter()
                .copied()
                .filter(|&m| g.is_creature(m) && !g.perm(m).phased && !has_type(g, m, "human"))
                .collect();
            if nh.is_empty() {
                continue;
            }
            let draw_n = nh.iter().map(|&m| epow(g, m)).max().unwrap_or(0);
            let atk = nh.iter().filter(|&&m| !g.perm(m).sick && !g.perm(m).tapped && !g.perm(m).noatk).count();
            if !post && atk >= 3 {
                o.push(Opt {
                    utility: 1.0 + atk as f64,
                    label: format!("{} (+3/+3)", d.name),
                    act: Some(Action::Plan { f: wildspeaker_pump, arg: c.0 as i64 }),
                });
            } else if draw_n >= 3 {
                o.push(Opt {
                    utility: 1.0 + 0.8 * draw_n as f64,
                    label: format!("{} (draw {draw_n})", d.name),
                    act: Some(Action::Plan { f: wildspeaker_draw, arg: c.0 as i64 }),
                });
            }
        }
    }
    o
}

fn card_arg(arg: i64) -> CardId {
    CardId((arg & 0xffff) as u16)
}

/// cast a card from hand for its cost (`cost_of`: taxes included), no choices
fn plain_cast(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = card_arg(arg);
    let (gn, pips) = cost_of(g, p, c).parts();
    if !g.player(p).hand.contains(&c) || !can_pay_price(g, p, c, gn, &pips, false) {
        return Ok(false);
    }
    if crate::ai::guards::kills_caster(g, p, c, |h| plain_cast(h, p, arg)) {
        return Ok(false);
    }
    if !pay_price(g, p, c, gn, &pips, false)? {
        return Ok(false);
    }
    crate::engine::cast::cast_card(g, p, c, "hand", Ctx::default())?;
    Ok(true)
}

/// Deadly Dispute: sacrifice an artifact or creature (a Treasure first), then cast it
/// what Deadly Dispute sacrifices: the cheapest Treasure, artifact or creature, or the cheapest one that the mana
/// does not need (`mana::can_pay_leaving`). A permanent has to be worth little; None: the card isn't offered
fn dispute_fodder(g: &Game, p: PlayerId, c: CardId) -> Option<crate::engine::cast::Fodder> {
    use crate::engine::cast::Fodder;
    let cost = cost_of(g, p, c);
    let leaves = |f: Fodder| crate::engine::mana::can_pay_leaving(g, p, c, &cost, f);
    let first = sac_fodder(g, p, "artifact or creature", None)?;
    let fits = |f: Fodder| matches!(f, Fodder::Treasure) || matches!(f, Fodder::Perm(m) if pval(g, m) < 3.0);
    if !fits(first) {
        return None;
    }
    if leaves(first) {
        return Some(first);
    }
    // the others in the order `sac_fodder` prefers them: a permanent worth next to nothing, a Treasure, the rest
    let others = crate::ai::values::read_as(g, p, || {
        let worth = |m: PermId| crate::engine::zones::sac_worth(g, m);
        let mut ms = crate::engine::cast::sac_candidates(g, p, "artifact or creature", None);
        ms.sort_by(|&a, &b| worth(a).total_cmp(&worth(b)));
        let at = ms.iter().position(|&m| worth(m) > 0.6).unwrap_or(ms.len());
        let mut fs: Vec<Fodder> = ms.into_iter().map(Fodder::Perm).collect();
        if g.player(p).treasures > 0 {
            fs.insert(at, Fodder::Treasure);
        }
        fs
    });
    others.into_iter().find(|&f| fits(f) && leaves(f))
}

fn dispute(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    use crate::engine::cast::Fodder;
    let c = card_arg(arg);
    let cost = cost_of(g, p, c);
    let fod = dispute_fodder(g, p, c);
    if !g.player(p).hand.contains(&c) || fod.is_none() {
        return Ok(false);
    }
    if crate::ai::guards::kills_caster(g, p, c, |h| dispute(h, p, arg)) {
        return Ok(false);
    }
    // the sacrificed Treasure can't also pay for the spell (Python pays first and can sacrifice a Treasure it spent,
    // leaving -1 Treasures; a u32 here would wrap to four billion), and the permanent sacrificed is not used up by
    // paying (`reserve::hold_for`)
    let tre = fod == Some(Fodder::Treasure);
    let keep = reserve::Held { treasures: tre as u32, ..Default::default() };
    let paid = reserve::holding(g, p, keep, |g| -> Res<bool> {
        let left = |g: &mut Game| Ok(!matches!(fod, Some(Fodder::Perm(m)) if !g.perm(m).on_bf));
        let Some(h) = reserve::hold_for(g, p, c, &cost, false, left)? else { return Ok(false) };
        // (the price as main's pays it: a symbol may take life)
        let (gn, pips) = cost.parts();
        reserve::holding(g, p, h, |g| crate::engine::mana::pay_price(g, p, c, gn, &pips, false))
    })?;
    if !paid {
        return Ok(false);
    }
    if tre {
        g.player_mut(p).sac_treasure();
    }
    let spent = crate::engine::cast::take_mana_record(g, p);
    match fod.unwrap() {
        Fodder::Treasure => {
            if !g.hooks.is_empty() {
                crate::engine::hooks::fire_trigger(
                    g,
                    Event::Sacrifice,
                    crate::hooks::Call::Sacrifice { p, what: crate::hooks::Sacrificed::Token("Treasure") },
                )?;
            }
        }
        Fodder::Perm(m) => die(g, m, "sac")?,
    }
    crate::engine::cast::put_mana_record(g, spent);
    crate::engine::cast::cast_card(g, p, c, "hand", Ctx { extra_paid: true, ..Ctx::default() })?;
    Ok(true)
}

/// a reanimation spell at a creature card in a graveyard
fn reanimate(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = card_arg(arg);
    let cd = CardId(((arg >> 16) & 0xffff) as u16);
    let src = PlayerId(((arg >> 32) & 0xff) as u8);
    let v = (arg >> 40) as f64 / 100.0;
    let (gn, pips) = cost_of(g, p, c).parts();
    if !g.player(p).hand.contains(&c) || !g.player(src).gy.contains(&cd) || !can_pay_price(g, p, c, gn, &pips, false) {
        return Ok(false);
    }
    if crate::ai::guards::kills_caster(g, p, c, |h| reanimate(h, p, arg)) {
        return Ok(false);
    }
    if !pay_price(g, p, c, gn, &pips, false)? {
        return Ok(false);
    }
    if !g.hooks.is_empty() && crate::cardcode::gy_response(g, p, v, src)? {
        decks::remove_from_hand(g, p, c);
        g.player_mut(p).gy.push(c);
        return Ok(true);
    }
    let ctx = Ctx { rean_target: Some(cd), rean_src: Some(src), rean_value: v, ..Ctx::default() };
    if g.player(p).key == "sephfs" && g.db.get(c).perm {
        // Animate Dead and the like as the effect only (as the seph deck models them): the card goes to the graveyard
        decks::remove_from_hand(g, p, c);
        let pl = g.player_mut(p);
        pl.spells_this_turn += 1;
        pl.stat("spells_cast", 1);
        pl.cast_names.insert(c);
        let Some((who, now)) = crate::engine::stack::cast_window(g, p, c, "hand", ctx, v, vec![])? else {
            return Ok(true);
        };
        g.player_mut(p).gy.push(c);
        crate::ai::seph_rean_resolve(g, who, c, &now)?;
        return Ok(true);
    }
    crate::engine::cast::cast_card(g, p, c, "hand", ctx)?;
    Ok(true)
}

/// Hydroid Krasis for X = all spare mana: draw and gain X/2, a creature with X counters
fn krasis(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = card_arg(arg);
    let x = super::brain::max_x(g, p, c, 1, false);
    if !g.player(p).hand.contains(&c) || x < 1 || !super::brain::pay_x(g, p, c, x, 1, false)? {
        return Ok(false);
    }
    decks::remove_from_hand(g, p, c);
    let pl = g.player_mut(p);
    pl.cast_names.insert(c);
    pl.spells_this_turn += 1;
    let spell = crate::engine::stack::cast_begin(g, p, c, "hand", Ctx { x, ..Ctx::default() }, 6.0, vec![])?;
    // (its cast trigger, `green_cards::krasis_cast`, is above it and happens even if the spell is countered)
    let Some((who, _)) = crate::engine::stack::cast_finish(g, p, spell)? else { return Ok(true) };
    // it enters with its X counters (a 0/0 would die as it entered)
    enter(g, who, c, Enter { was_cast: true, x, orig: (who != p).then_some(p), ..Enter::default() })?;
    Ok(true)
}

/// Primal Might: your creature gets +X/+X, then fights theirs
fn primal_might(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let c = card_arg(arg);
    let me = PermId(((arg >> 16) & 0xff_ffff) as u32);
    let foe = PermId((arg >> 40) as u32);
    let x = super::brain::max_x(g, p, c, 1, false);
    if !g.player(p).hand.contains(&c) || !super::brain::pay_x(g, p, c, x, 1, false)? {
        return Ok(false);
    }
    decks::remove_from_hand(g, p, c);
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    let aimed = Ctx { perms: vec![me, foe], x, ..Ctx::default() };
    let Some((who, now)) = crate::engine::stack::cast_window(g, p, c, "hand", aimed, 4.0, vec![])? else {
        return Ok(true);
    };
    g.player_mut(p).gy.push(c);
    // "creature you control" and "creature you don't control", of whoever controls it now
    let mine = |g: &Game, m: PermId| g.perm(m).on_bf && !g.perm(m).phased && g.player(who).perms.contains(&m);
    let Some(&me) = now.perms.first().filter(|&&m| mine(g, m)) else { return Ok(true) };
    let pt = &mut g.perm_mut(me).eot_pt;
    pt.0 += now.x;
    pt.1 += now.x;
    if let Some(&foe) = now.perms.get(1).filter(|&&m| g.perm(m).on_bf && !g.perm(m).phased && !mine(g, m)) {
        let kind = format!("dmg{}", epow(g, me));
        apply_removal(g, Some(who), foe, &kind, Some(c))?;
    }
    Ok(true)
}

/// None: not cast. Some(None): cast and countered. Some(who): it resolves for who
fn wildspeaker_cast(g: &mut Game, p: PlayerId, c: CardId) -> Res<Option<Option<PlayerId>>> {
    let (gn, pips) = cost_of(g, p, c).parts();
    if !g.player(p).hand.contains(&c) || !can_pay_price(g, p, c, gn, &pips, false) {
        return Ok(None);
    }
    decks::remove_from_hand(g, p, c);
    if !pay_price(g, p, c, gn, &pips, false)? {
        g.player_mut(p).hand.push(c); // unpaid: the card stays in hand
        return Ok(None);
    }
    let pl = g.player_mut(p);
    pl.spells_this_turn += 1;
    pl.stat("spells_cast", 1);
    pl.cast_names.insert(c);
    let Some((who, _)) = crate::engine::stack::cast_window(g, p, c, "hand", Ctx::default(), 4.0, vec![])? else {
        return Ok(Some(None));
    };
    g.player_mut(p).gy.push(c);
    Ok(Some(Some(who)))
}

/// Return of the Wildspeaker: non-Humans get +3/+3
fn wildspeaker_pump(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let Some(cast) = wildspeaker_cast(g, p, card_arg(arg))? else { return Ok(false) };
    let Some(p) = cast else { return Ok(true) };
    for m in g.player(p).perms.clone() {
        if g.is_creature(m) && !has_type(g, m, "human") {
            let pt = &mut g.perm_mut(m).eot_pt;
            pt.0 += 3;
            pt.1 += 3;
        }
    }
    Ok(true)
}

/// Return of the Wildspeaker: draw cards equal to your biggest non-Human's power
fn wildspeaker_draw(g: &mut Game, p: PlayerId, arg: i64) -> Res<bool> {
    let Some(cast) = wildspeaker_cast(g, p, card_arg(arg))? else { return Ok(false) };
    let Some(p) = cast else { return Ok(true) };
    let n = g
        .player(p)
        .perms
        .iter()
        .filter(|&&m| g.is_creature(m) && !g.perm(m).phased && !has_type(g, m, "human"))
        .map(|&m| epow(g, m))
        .max()
        .unwrap_or(0);
    draw(g, p, n as u32, false)?;
    Ok(true)
}

// ------------------------------------------------------------------ protection (outside decks)
#[derive(Clone, Copy, PartialEq)]
enum Where {
    Hand,
    BfSac,
    BfTap,
    BfSelfDiscard,
    /// sacrifice another creature (Cartel Aristocrat)
    BfSacOther,
}

#[derive(Clone, Copy, PartialEq)]
enum How {
    /// any targeted removal of that permanent
    AllTargeted,
    /// destroy or damage only
    Indes,
    /// destroy or damage, for creature tokens only (Ainok Strike Leader)
    TokenIndes,
    /// targeted removal from a coloured source
    Color,
    /// any targeted removal (creature, nontoken)
    Blink,
    HexproofIndes,
    Phase,
    /// --- generic-paths: any targeted removal of a creature (it gains hexproof: Blossoming Defense, +2/+2)
    Hexproof,
    /// --- generic-paths: any targeted removal of a creature, which phases out (Slip Out the Back, a +1/+1 counter)
    PhaseOne,
    /// --- generic-paths: targeted removal other than a bounce, of a nontoken creature that is not a commander (it
    /// can go to the command zone anyway), which returns to its owner's hand (Angelic Shield)
    Bounce,
    /// --- generic-paths: the creature (nontoken) is exiled until the next end step (Eerie Interlude): targeted removal
    /// of it, or a wipe that hits creatures (every nontoken creature goes)
    Interlude,
}

#[derive(Clone, Copy, PartialEq)]
enum Scope {
    One,
    Creatures,
    Perms,
    Selfish,
}

/// a protector: (name, where, cost, what it saves, scope, free while you control your commander)
type Protector = (&'static str, Where, Option<(u32, &'static str)>, How, Scope, bool);

/// pool_ai.PROTECTORS, with the entries rules.py (Siren Stormtamer) and rules2.py (Cartel Aristocrat) add as they load
const PROTECTORS: [Protector; 32] = [
    ("Heroic Intervention", Where::Hand, Some((1, "G")), How::HexproofIndes, Scope::Perms, false),
    ("Teferi's Protection", Where::Hand, Some((2, "W")), How::Phase, Scope::Perms, false),
    ("Flawless Maneuver", Where::Hand, Some((2, "W")), How::Indes, Scope::Creatures, true),
    ("Boros Charm", Where::Hand, Some((0, "RW")), How::Indes, Scope::Perms, false),
    ("Deflecting Swat", Where::Hand, Some((2, "R")), How::AllTargeted, Scope::One, true),
    ("Gods Willing", Where::Hand, Some((0, "W")), How::Color, Scope::One, false),
    ("Valorous Stance", Where::Hand, Some((1, "W")), How::Indes, Scope::One, false),
    ("Ephemerate", Where::Hand, Some((0, "W")), How::Blink, Scope::One, false),
    ("Restoration Angel", Where::Hand, Some((3, "W")), How::Blink, Scope::One, false),
    ("Selfless Spirit", Where::BfSac, None, How::Indes, Scope::Creatures, false),
    ("Mother of Runes", Where::BfTap, None, How::Color, Scope::One, false),
    ("Giver of Runes", Where::BfTap, None, How::AllTargeted, Scope::One, false), // colorless or a colour
    ("Dream Trawler", Where::BfSelfDiscard, None, How::AllTargeted, Scope::Selfish, false),
    ("Benevolent Bodyguard", Where::BfSac, None, How::Color, Scope::One, false),
    ("Alseid of Life's Bounty", Where::BfSac, Some((1, "")), How::Color, Scope::One, false),
    ("Siren Stormtamer", Where::BfSac, Some((0, "U")), How::AllTargeted, Scope::One, false), // rules.py
    ("Cartel Aristocrat", Where::BfSacOther, None, How::Color, Scope::Selfish, false),       // rules2.py
    ("Ainok Strike Leader", Where::BfSac, None, How::TokenIndes, Scope::Creatures, false),   // t0_zurgo
    // --- Tier 3 (marwyn): hexproof until end of turn (split second: no response)
    ("Legolas's Quick Reflexes", Where::Hand, Some((0, "G")), How::AllTargeted, Scope::One, false),
    // --- Tiers 4/5 (winota): Flare of Fortitude (or a nontoken white creature sacrificed: `use_protector`; life
    // locked until end of turn: t45_winota::after_protector), Boromir (the Ring tempts you), Lena (only creatures with
    // less power than hers: `protect`, `wipe_response`)
    ("Flare of Fortitude", Where::Hand, Some((2, "WW")), How::HexproofIndes, Scope::Perms, false),
    ("Boromir, Warden of the Tower", Where::BfSac, None, How::Indes, Scope::Creatures, false),
    ("Lena, Selfless Champion", Where::BfSac, None, How::Indes, Scope::Creatures, false),
    // --- Tiers 1/2 (brago-meren): Ghostly Flicker blinks the creature (its second target is left out here)
    ("Ghostly Flicker", Where::Hand, Some((2, "U")), How::Blink, Scope::One, false),
    // --- generic-paths (2026-11-01): the protection cards only a deleted hand AI used (galadriel: Formation, Make a
    // Stand, Rootborn Defenses, Eerie Interlude; thrasios: Blossoming Defense; sauron: Slip Out the Back, Not of This
    // World; alela: Angelic Shield), for any deck holding them (`documents/audit/phase4/generic-paths-2026-11-01.md`)
    ("Unbreakable Formation", Where::Hand, Some((2, "W")), How::Indes, Scope::Creatures, false),
    ("Make a Stand", Where::Hand, Some((2, "W")), How::Indes, Scope::Creatures, false),
    ("Rootborn Defenses", Where::Hand, Some((2, "W")), How::Indes, Scope::Creatures, false),
    ("Blossoming Defense", Where::Hand, Some((0, "G")), How::Hexproof, Scope::One, false),
    ("Slip Out the Back", Where::Hand, Some((0, "U")), How::PhaseOne, Scope::One, false),
    // {7}, free against removal aimed at a creature of power 7 or more (`use_protector`)
    ("Not of This World", Where::Hand, Some((7, "")), How::AllTargeted, Scope::One, false),
    ("Angelic Shield", Where::BfSac, None, How::Bounce, Scope::One, false),
    ("Eerie Interlude", Where::Hand, Some((2, "W")), How::Interlude, Scope::Creatures, false),
    // --- Karn, Gilded Guardian (kg-e4): Cloudshift blinks him out of the removal (and he draws again). A protector only
    // for him and for the trostani deck (`protect_cands`): every other deck holds Cloudshift for value or a combo, as before
    ("Cloudshift", Where::Hand, Some((0, "W")), How::Blink, Scope::One, false),
];

const WIPE_INDES: [&str; 8] = ["destroy", "dmg13", "austere", "austere2", "nib", "vandal", "brutal", "ignite"];

fn destroyish(kind: &str) -> bool {
    kind == "destroy" || kind.starts_with("dmg")
}

fn protector(name: &str) -> Option<usize> {
    PROTECTORS.iter().position(|x| x.0 == name)
}

/// --- b1a: a name pool_ai.PROTECTORS lists (a plan's `[[hold]]` row must name a protector or a counter)
pub(super) fn is_protector(name: &str) -> bool {
    protector(name).is_some()
}

/// pool_ai.worth_protecting
fn worth_protecting(g: &Game, p: PlayerId, m: PermId) -> bool {
    let x = g.perm(m);
    let kc = plans::config(g.player(p).key).key_cards;
    pval(g, m) >= 4.0
        || x.is_cmd
        // --- phase4-plans: a plan file's holds name what they protect
        || x.cd.is_some_and(|c| {
            let n = &g.db.get(c).name;
            kc.iter().any(|k| *k.0 == **n) || super::plan_data::protects(g, p, n)
        })
}

/// t5-hold-b: what `worth_protecting` names without its value clause: a commander, a combo piece, or a plan file's key
/// card or protect row. The hold for a protection spell is kept only for these (`brain::protection_hold`)
pub(super) fn worth_holding_for(g: &Game, p: PlayerId, m: PermId) -> bool {
    let x = g.perm(m);
    let kc = plans::config(g.player(p).key).key_cards;
    x.is_cmd
        || x.cd.is_some_and(|c| {
            let n = &g.db.get(c).name;
            crate::cardcode::is_combo_piece(g, c)
                || kc.iter().any(|k| *k.0 == **n)
                || super::plan_data::protects(g, p, n)
        })
}

/// pool_ai._saves
fn saves(g: &Game, how: How, kind: &str, m: Option<PermId>, spell: Option<CardId>, targeted: bool) -> bool {
    match how {
        How::Phase => true,
        How::HexproofIndes => targeted || WIPE_INDES.contains(&kind),
        How::Indes => destroyish(kind) || (!targeted && WIPE_INDES.contains(&kind)),
        How::TokenIndes => {
            if targeted {
                destroyish(kind) && m.is_some_and(|m| g.perm(m).token)
            } else {
                WIPE_INDES.contains(&kind)
            }
        }
        // --- generic-paths: Eerie Interlude exiles every nontoken creature from a wipe that hits creatures
        How::Interlude if !targeted => !matches!(kind, "vandal" | "evac"),
        _ if !targeted => false,
        How::AllTargeted => true,
        // (exiled and returned, a permanent taken from another player goes back to them: nothing is saved)
        How::Blink | How::Interlude => {
            m.is_some_and(|m| g.is_creature(m) && !g.perm(m).token && g.perm(m).orig == g.perm(m).owner)
        }
        How::Color => spell.is_some_and(|s| g.db.get(s).pips.chars().any(|ch| "WUBRG".contains(ch))),
        How::Hexproof | How::PhaseOne => m.is_some_and(|m| g.is_creature(m)),
        How::Bounce => kind != "bounce" && m.is_some_and(|m| g.is_creature(m) && !g.perm(m).token && !g.perm(m).is_cmd),
    }
}

/// pool_ai._options: (protector index, its source permanent) p could use now
fn protector_options(g: &Game, p: PlayerId, m: Option<PermId>) -> Vec<(usize, Option<PermId>)> {
    let mut out = vec![];
    for &c in &g.player(p).hand {
        if let Some(i) = protector(&g.db.get(c).name)
            && PROTECTORS[i].1 == Where::Hand
        {
            out.push((i, None));
        }
    }
    for &x in &g.player(p).perms {
        let px = g.perm(x);
        let Some(cd) = px.cd else { continue };
        // --- model-gaps-a3: Marvin, Murderous Mimic has the protective abilities (Mother of Runes ...) of the other
        // creatures p controls: each of their names is a protector with Marvin as its source
        let mut names: Vec<&str> = vec![&g.db.get(cd).name];
        if &*g.db.get(cd).name == crate::impls::newcards_b::MARVIN {
            for &d in &g.player(p).perms {
                let y = g.perm(d);
                if d != x && y.on_bf && !y.phased && !y.neutered && g.is_creature(d) && y.name != px.name {
                    if let Some(dc) = y.cd {
                        let n: &str = &g.db.get(dc).name;
                        if !names.contains(&n) {
                            names.push(n);
                        }
                    }
                }
            }
        }
        for n in names {
            let Some(i) = protector(n) else { continue };
            if PROTECTORS[i].1 == Where::Hand || px.phased || crate::cardcode::ability_locked(g, x, p) {
                continue;
            }
            if PROTECTORS[i].0 == "Giver of Runes" && Some(x) == m {
                continue; // "another target creature"
            }
            if PROTECTORS[i].4 == Scope::Selfish && Some(x) != m {
                continue;
            }
            out.push((i, Some(x)));
        }
    }
    out
}

/// pool_ai._use: pay for and use protector i; true if it happened
fn use_protector(g: &mut Game, p: PlayerId, i: usize, src: Option<PermId>, m: Option<PermId>) -> Res<bool> {
    let (name, wh, cost, _, _, free_cmd) = PROTECTORS[i];
    match wh {
        Where::Hand => {
            let Some(c) = g.player(p).hand.iter().copied().find(|&x| &*g.db.get(x).name == name) else {
                return Ok(false);
            };
            if !castable(g, p, c, "hand") {
                return Ok(false);
            }
            // --- generic-paths: Not of This World costs {7} less against removal aimed at a creature of power 7+
            let notw = name == "Not of This World" && m.is_some_and(|m| g.is_creature(m) && epow(g, m) >= 7);
            // (a hoser counters what nothing is paid for: Vexing Bauble, Lavinia, Boromir, Void Mirror, Chalice)
            let wasted = crate::engine::cast::ai_wastes_free_cast(g, p, c);
            let free = ((free_cmd && commander_out(g, p)) || notw) && !wasted;
            let (cg, cp) = cost.unwrap();
            let cost = crate::engine::mana::cost_of_alt(g, p, c, cg, cp); // cost increases apply (CR 601.2f)
            // --- Tiers 4/5 (winota): Flare of Fortitude's alternative cost, a nontoken white creature
            // Ghostly Flicker exiles two: the creature saved and something else (with nothing else it can't be cast)
            let slotted = crate::impls::slotted::has(g, c);
            let mut both = vec![];
            if name == "Ghostly Flicker" {
                let second = m.and_then(|m| crate::impls::t12_brago_meren::flicker_second(g, p, m));
                let (Some(m), Some(second)) = (m, second) else { return Ok(false) };
                both = vec![m, second];
            }
            let fodder = if !free && !can_pay_spell(g, p, c, &cost, false) {
                match crate::impls::t45_winota::flare_fodder(g, p, name, None).filter(|_| !wasted) {
                    Some(f) => Some(f),
                    None => return Ok(false),
                }
            } else {
                None
            };
            // no mana cost (the creature, or the commander's permission): the cost increases are still paid
            if (free || fodder.is_some()) && !crate::engine::cast::pay_free(g, p, c, "hand")?.ok() {
                return Ok(false);
            }
            decks::remove_from_hand(g, p, c); // off the hand before paying: a Treasure payment can trigger responses
            if let Some(f) = fodder {
                let spent = crate::engine::cast::take_mana_record(g, p);
                die(g, f, "sac")?;
                crate::engine::cast::put_mana_record(g, spent);
            } else if !free && !pay_spell(g, p, c, &cost, false)?.checked() {
                g.player_mut(p).hand.push(c); // nothing was paid: the card never left
                return Ok(false);
            }
            let pl = g.player_mut(p);
            pl.spells_this_turn += 1;
            pl.stat("spells_cast", 1);
            pl.cast_names.insert(c);
            // a spell that targets the creature it saves says so (a response may change it)
            const AT_THE_SPELL: [&str; 3] = ["Deflecting Swat", "Siren Stormtamer", "Not of This World"];
            let one = PROTECTORS[i].4 == Scope::One && name != "Restoration Angel" && !AT_THE_SPELL.contains(&name);
            let mut aimed = Ctx { target: m.filter(|_| one), ..Ctx::default() };
            if name == "Eerie Interlude" {
                // the creature saved; against a wipe, every one that comes back
                both = match m {
                    Some(m) => vec![m],
                    None => g
                        .player(p)
                        .perms
                        .iter()
                        .copied()
                        .filter(|&x| g.is_creature(x) && !g.perm(x).token && !g.perm(x).phased)
                        .collect(),
                };
            }
            if slotted {
                crate::impls::slotted::set(g, p, &mut aimed, both.into_iter().map(|x| (Some(x), None)).collect());
            }
            let sent = aimed.target;
            let Some((who, now)) = crate::engine::stack::cast_window(g, p, c, "hand", aimed, 4.0, vec![])? else {
                return Ok(false); // countered: nothing is saved
            };
            match name {
                "Ephemerate" if who == p => {
                    let pl = g.player_mut(p);
                    pl.exile.push(c);
                    pl.rebound.push(c);
                }
                "Teferi's Protection" => g.player_mut(p).exile.push(c),
                "Restoration Angel" => {
                    let how = Enter { was_cast: true, orig: (who != p).then_some(p), ..Enter::default() };
                    enter(g, who, c, how)?;
                }
                _ => g.player_mut(p).gy.push(c),
            }
            if who != p {
                if name != "Restoration Angel" {
                    crate::engine::cast::resolve(g, who, c, &now, crate::sym::intern("copy"))?;
                }
                return Ok(false); // taken: it saves nothing of p's
            }
            if slotted {
                // its card code carries it out, on the targets it has now (a redirected one included)
                crate::engine::cast::resolve(g, p, c, &now, crate::sym::intern("copy"))?;
                if m.is_some_and(|m| !now.slots.iter().any(|x| x.0 == Some(m))) {
                    return Ok(false); // aimed elsewhere
                }
            } else if now.target != sent {
                protector_effect(g, p, name, now.target)?;
                return Ok(false); // aimed elsewhere
            }
        }
        _ => {
            let Some(s) = src.filter(|&s| g.perm(s).on_bf && g.perm(s).owner == p) else { return Ok(false) };
            match wh {
                Where::BfTap => {
                    if g.perm(s).tapped || crate::engine::combat::tap_sick(g, s) {
                        return Ok(false);
                    }
                    g.perm_mut(s).tapped = true;
                }
                Where::BfSelfDiscard => {
                    if g.player(p).hand.is_empty() {
                        return Ok(false);
                    }
                    discard_worst(g, p, 1)?;
                    g.perm_mut(s).tapped = true;
                }
                Where::BfSacOther => {
                    // Cartel Aristocrat: sacrifice another creature
                    let fod: Vec<PermId> = g
                        .player(p)
                        .perms
                        .iter()
                        .copied()
                        .filter(|&x| g.is_creature(x) && x != s && !g.perm(x).is_cmd)
                        .collect();
                    let Some(x) = min_by(&fod, |x| pval(g, x)) else { return Ok(false) };
                    die(g, x, "sac")?;
                }
                _ => {
                    if let Some((cg, cp)) = cost {
                        if !can_pay(g, p, cg, cp, false) {
                            return Ok(false);
                        }
                        if !pay(g, p, cg, cp, false)?.ok() {
                            return Ok(false);
                        }
                    }
                    die(g, s, "sac")?;
                }
            }
        }
    }
    g.player_mut(p).stat("protection_used", 1);
    crate::glog!(g, "    {} protects with {name}", g.player(p).name);
    crate::impls::t45_winota::after_protector(g, p, name)?; // --- Tiers 4/5 (winota)
    Ok(true)
}

/// pool_ai._worth_whole_board: Teferi's Protection on one targeted removal only for the commander or a permanent
/// carrying at least 40% of the board's value
pub(crate) fn worth_whole_board(g: &Game, owner: PlayerId, m: PermId) -> bool {
    if g.perm(m).is_cmd {
        return true;
    }
    let board: f64 = g.player(owner).perms.iter().filter(|&&x| !g.perm(x).phased).map(|&x| pval(g, x)).psum();
    board > 0.0 && pval(g, m) >= 0.4 * board
}

/// the protectors owner could use now that would save m from targeted removal `kind`, cheapest first: (rank, protector
/// index, its source permanent). `heur`: with the heuristic's own limit (Teferi's Protection on one targeted removal
/// only for the commander or 40% of the board)
fn protect_cands(
    g: &Game,
    owner: PlayerId,
    m: PermId,
    kind: Sym,
    spell: Option<CardId>,
    heur: bool,
) -> Vec<(u32, usize, Option<PermId>)> {
    let mut cands: Vec<(u32, usize, Option<PermId>)> = vec![];
    for (i, src) in protector_options(g, owner, Some(m)) {
        let (name, wh, _, how, scope, _) = PROTECTORS[i];
        if matches!(scope, Scope::One | Scope::Creatures)
            && !g.is_creature(m)
            && !matches!(how, How::HexproofIndes | How::Phase | How::AllTargeted)
        {
            continue;
        }
        if !saves(g, how, kind, Some(m), spell, true) {
            continue;
        }
        if how == How::Blink {
            // Karn, Gilded Guardian: a blink that would deck the owner (or return a stolen Karn) is no protection: losing
            // him to the command zone is better. Cloudshift protects only him, and in the trostani deck (blink away
            // from targeted removal: the spell fizzles, the enters trigger happens again).
            let bonus = crate::impls::karn_gilded::reenter_bonus(g, owner, m, false);
            let cloudshift_off =
                name == "Cloudshift" && bonus.is_none() && !crate::impls::trostani_misc::cloudshift_protects(g, owner);
            if bonus.is_some_and(|v| v < 0.0) || cloudshift_off {
                continue;
            }
        }
        if heur && name == "Teferi's Protection" && !worth_whole_board(g, owner, m) {
            continue; // kept for wipes and lethal
        }
        if !crate::impls::t45_winota::lena_saves(g, name, src, m) {
            continue; // --- Tiers 4/5 (winota): Lena saves only creatures with less power than hers
        }
        // a protector that targets m (Giver of Runes, Eerie Interlude, Ephemerate ...) is a source of its colours: a
        // creature with protection from them (a white Giver, a creature wearing Sword of Hearth and Home) is no target
        // (Deflecting Swat, Siren Stormtamer and Not of This World target the removal spell or ability, not the creature)
        const TARGETS_THE_SPELL: [&str; 3] = ["Deflecting Swat", "Siren Stormtamer", "Not of This World"];
        if (scope == Scope::One || name == "Eerie Interlude") && !TARGETS_THE_SPELL.contains(&name) && {
            let cols = match src {
                Some(s) => crate::engine::values::colors_of(g, s),
                None => g
                    .player(owner)
                    .hand
                    .iter()
                    .find(|&&c| &*g.db.get(c).name == name)
                    .map_or(crate::cards::Colors::NONE, |&c| g.db.get(c).colors),
            };
            crate::engine::values::protected_from(g, m, cols)
        } {
            continue;
        }
        // cheapest first: permanents that tap, then one-shot cards; save the board-wide ones for wipes
        let rank = match wh {
            Where::BfTap | Where::BfSelfDiscard => 0,
            Where::Hand | Where::BfSacOther => 1,
            Where::BfSac => 2,
        } + if matches!(scope, Scope::One | Scope::Selfish) { 0 } else { 3 };
        cands.push((rank, i, src));
    }
    cands.sort_by_key(|x| x.0);
    cands
}

/// use protector i (from src) to save owner's permanent m from targeted removal: true if it was used
fn protect_with(g: &mut Game, owner: PlayerId, m: PermId, i: usize, src: Option<PermId>) -> Res<bool> {
    if !use_protector(g, owner, i, src, Some(m))? {
        return Ok(false);
    }
    let (name, _, _, how, _, _) = PROTECTORS[i];
    if name == "Teferi's Protection" {
        teferis_protection(g, owner);
    } else if how == How::Phase {
        for x in g.player(owner).perms.clone() {
            g.perm_mut(x).phased = true;
        }
        if !g.control_links.is_empty() {
            crate::engine::control::end_links(g);
        }
    } else if name == "Ghostly Flicker" {
        // (carried out as it resolved, both targets: `use_protector`)
    } else if how == How::Blink && g.perm(m).on_bf && g.perm(m).owner == owner {
        let (cd, orig, is_cmd) = (g.perm(m).cd, g.perm(m).orig, g.perm(m).is_cmd);
        leave(g, m)?;
        if let Some(cd) = cd {
            let n = enter(g, owner, cd, Enter { orig: Some(orig), ..Enter::default() })?;
            g.perm_mut(n).is_cmd = is_cmd;
            crate::engine::zones::exiled_from_bf(g, m, Some(n))?; // exiled and returned: Soulherder, Syr Vondam
        }
    } else {
        protector_effect(g, owner, name, Some(m))?;
    }
    Ok(true)
}

/// --- generic-paths: what the protection cards added on 2026-11-01 do besides stopping the removal (m: the creature
/// saved; None: a wipe, every creature): the Oracle effects that last past the response
fn protector_effect(g: &mut Game, p: PlayerId, name: &str, m: Option<PermId>) -> Res {
    let live = |g: &Game, x: PermId| g.perm(x).on_bf && !g.perm(x).phased && g.perm(x).owner == p;
    let mine: Vec<PermId> = g.player(p).perms.iter().copied().filter(|&x| g.is_creature(x) && live(g, x)).collect();
    match name {
        "Unbreakable Formation" => {
            use crate::state::Step;
            let addendum = g.active == Some(p) && matches!(g.step, Step::Main1 | Step::Main2);
            crate::impls::galadriel::formation(g, p, addendum);
        }
        "Make a Stand" => {
            for x in mine {
                g.perm_mut(x).eot_pt.0 += 1;
                if !g.perm(x).eot_kw.contains(&"indestructible") {
                    g.perm_mut(x).eot_kw.push("indestructible");
                }
            }
        }
        "Rootborn Defenses" => crate::impls::zur::rootborn(g, p)?,
        "Blossoming Defense" => {
            if let Some(m) = m.filter(|&m| live(g, m)) {
                g.perm_mut(m).eot_pt.0 += 2;
                g.perm_mut(m).eot_pt.1 += 2;
            }
        }
        "Slip Out the Back" => {
            if let Some(m) = m.filter(|&m| live(g, m)) {
                repl::put_plus(g, m, 1);
                let worn: Vec<PermId> =
                    g.player(p).perms.iter().copied().filter(|&x| g.perm(x).attached == Some(m)).collect();
                for x in worn.into_iter().chain([m]) {
                    g.perm_mut(x).phased = true;
                }
                if !g.control_links.is_empty() {
                    crate::engine::control::end_links(g);
                }
            }
        }
        "Angelic Shield" => {
            if let Some(m) = m.filter(|&m| live(g, m)) {
                crate::engine::zones::bounce(g, m)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// --- phase4-search-b: the protection decision's options for the search: (label, protector index, source), the
/// protectors that would save m (the heuristic's limit off), at most `k`, cheapest first
pub fn protect_options(
    g: &Game,
    owner: PlayerId,
    m: PermId,
    kind: Sym,
    spell: Option<CardId>,
    k: usize,
) -> Vec<(String, usize, Option<PermId>)> {
    protect_cands(g, owner, m, kind, spell, false)
        .into_iter()
        .take(k)
        .map(|(_, i, src)| (format!("prot:{}:{:?}", PROTECTORS[i].0, src.map(|s| s.0)), i, src))
        .collect()
}

/// --- phase4-search-b: the heuristic's protection decision, without using it: the protector it would try first
/// (None: it would let the removal resolve)
pub fn protect_heuristic(
    g: &Game,
    owner: PlayerId,
    m: PermId,
    kind: Sym,
    spell: Option<CardId>,
) -> Option<(usize, Option<PermId>)> {
    if !worth_protecting(g, owner, m) {
        return None;
    }
    protect_cands(g, owner, m, kind, spell, true).first().map(|x| (x.1, x.2))
}

/// --- phase4-search-b: one option of the protection decision in a look-ahead copy: protector i from src
pub fn protect_play(g: &mut Game, owner: PlayerId, m: PermId, i: usize, src: Option<PermId>) -> Res<bool> {
    protect_with(g, owner, m, i, src)
}

/// pool_ai.protect: targeted removal is aimed at owner's permanent m: respond if it's worth it
pub fn protect(
    g: &mut Game,
    owner: PlayerId,
    m: PermId,
    kind: Sym,
    _actor: Option<PlayerId>,
    spell: Option<CardId>,
) -> Res<bool> {
    let note = super::ismcts::noting(g, owner); // --- phase4-search-b: how often it comes up
    if note {
        let hot = !protect_cands(g, owner, m, kind, spell, false).is_empty();
        super::ismcts::note(g, owner, crate::state::SearchCost::PROTECT, hot, false);
    }
    if let Some(r) = super::ismcts::choose_protect(g, owner, m, kind, _actor, spell)? {
        return Ok(r); // --- phase4-search-b: searched (AI_SEARCH_B)
    }
    if !worth_protecting(g, owner, m) {
        return crate::cardcode::sac_in_response(g, owner, m, kind);
    }
    for (_, i, src) in protect_cands(g, owner, m, kind, spell, true) {
        if protect_with(g, owner, m, i, src)? {
            if note {
                super::ismcts::note(g, owner, crate::state::SearchCost::PROTECT, false, true);
            }
            return Ok(true);
        }
    }
    crate::cardcode::sac_in_response(g, owner, m, kind)
}

/// the protectors q could use now that would save its board from a wipe of `kind`, in the heuristic's order (those
/// that sacrifice themselves first); Lena's and Ainok's own rules are checked when they are used
fn wipe_cands(g: &Game, q: PlayerId, kind: Sym) -> Vec<(usize, Option<PermId>)> {
    let mut opts = protector_options(g, q, None);
    opts.sort_by_key(|&(i, _)| PROTECTORS[i].1 != Where::BfSac);
    opts.retain(|&(i, _)| {
        let (_, _, _, how, scope, _) = PROTECTORS[i];
        !matches!(scope, Scope::One | Scope::Selfish) && saves(g, how, kind, None, None, false)
    });
    opts
}

/// use protector i (from src) against a wipe: its answer ('all', 'indes'), None if it wasn't used
fn wipe_with(g: &mut Game, q: PlayerId, i: usize, src: Option<PermId>) -> Res<Option<Sym>> {
    if !use_protector(g, q, i, src, None)? {
        return Ok(None);
    }
    let (name, _, _, how, _, _) = PROTECTORS[i];
    if name == "Teferi's Protection" {
        teferis_protection(g, q);
        return Ok(Some("all"));
    }
    if how == How::Phase {
        for x in g.player(q).perms.clone() {
            g.perm_mut(x).phased = true;
        }
        if !g.control_links.is_empty() {
            crate::engine::control::end_links(g);
        }
        return Ok(Some("all"));
    }
    protector_effect(g, q, name, None)?; // --- generic-paths
    if how == How::Interlude {
        return Ok(Some("interlude")); // the creatures are in exile: the wipe hits what is left
    }
    Ok(Some("indes"))
}

/// --- phase4-search-b: the wipe response's options for the search: (label, protector index, source), the
/// board-wide protectors that would save q's board (not Lena, whose save is her own rule), at most `k`
pub fn wipe_options(g: &Game, q: PlayerId, kind: Sym, k: usize) -> Vec<(String, usize, Option<PermId>)> {
    wipe_cands(g, q, kind)
        .into_iter()
        .filter(|&(i, _)| PROTECTORS[i].0 != "Lena, Selfless Champion")
        .take(k)
        .map(|(i, src)| (format!("wipe:{}:{:?}", PROTECTORS[i].0, src.map(|s| s.0)), i, src))
        .collect()
}

/// --- phase4-search-b: would the heuristic use protector i against a wipe (Ainok Strike Leader only when the tokens
/// carry the board)
pub fn wipe_heuristic_takes(g: &Game, q: PlayerId, i: usize) -> bool {
    PROTECTORS[i].3 != How::TokenIndes || crate::impls::t0_zurgo::tokens_carry_board(g, q)
}

/// --- phase4-search-b: one option of the wipe response in a look-ahead copy: protector i from src
pub fn wipe_play(g: &mut Game, q: PlayerId, i: usize, src: Option<PermId>) -> Res<Option<Sym>> {
    wipe_with(g, q, i, src)
}

/// pool_ai.wipe_response: a board wipe is about to hit q: 'all' (everything saved), 'indes', or None
pub fn wipe_response(g: &mut Game, q: PlayerId, kind: Sym, caster: PlayerId) -> Res<Option<Sym>> {
    let loss = decks::wipe_loss(g, q, kind, caster); // by the wipe's own rule: Vandalblast spares creatures
    if loss < 6.0 {
        return Ok(None);
    }
    let note = super::ismcts::noting(g, q); // --- phase4-search-b: how often it comes up
    if note {
        let charm = g.player(q).hand.iter().any(|&c| &*g.db.get(c).name == "Golgari Charm");
        let hot = !wipe_cands(g, q, kind).is_empty() || charm;
        super::ismcts::note(g, q, crate::state::SearchCost::WIPE, hot, false);
    }
    let r = wipe_heuristic(g, q, kind, caster)?;
    if note && r.is_some() {
        super::ismcts::note(g, q, crate::state::SearchCost::WIPE, false, true);
    }
    Ok(r)
}

fn wipe_heuristic(g: &mut Game, q: PlayerId, kind: Sym, caster: PlayerId) -> Res<Option<Sym>> {
    if let Some(r) = super::ismcts::choose_wipe(g, q, kind, caster)? {
        return Ok(r); // --- phase4-search-b: searched (AI_SEARCH_B)
    }
    if kind == "destroy" && crate::cardcode::regen_wipe(g, q)? {
        return Ok(Some("indes"));
    }
    for (i, src) in wipe_cands(g, q, kind) {
        let name = PROTECTORS[i].0;
        if let Some(saved) = crate::impls::t45_winota::lena_wipe(g, q, name, src, kind)? {
            if saved {
                return Ok(None); // --- Tiers 4/5 (winota): Lena made the small creatures indestructible
            }
            continue;
        }
        if PROTECTORS[i].3 == How::TokenIndes && !crate::impls::t0_zurgo::tokens_carry_board(g, q) {
            continue; // only the tokens would live
        }
        if let Some(r) = wipe_with(g, q, i, src)? {
            return Ok(Some(r));
        }
    }
    Ok(None)
}

// ------------------------------------------------------------------ attacking (outside decks)
fn evasive(g: &Game, m: PermId) -> bool {
    crate::dsl::has_kw(g, m, "unblockable")
        || g.perm(m).fly
        || crate::dsl::has_kw(g, m, "flying")
        || crate::impls::t45_yuriko::evasive(g, m) // Tiers 4/5 (yuriko): fear, Mothdust Changeling
}

fn untapped_blockers(g: &Game, q: PlayerId) -> Vec<PermId> {
    g.player(q).perms.iter().copied().filter(|&b| g.is_creature(b) && !g.perm(b).tapped && !g.perm(b).phased).collect()
}

/// pool_ai.attack_filter: keep home attackers that would just die to a good block (a blocker that kills it and
/// survives). Evasive creatures, lethal swings and attacks with more attackers than good blockers go ahead.
pub fn attack_filter(g: &mut Game, p: PlayerId, atk: Vec<PermId>, d: PlayerId) -> Vec<PermId> {
    if atk.is_empty() {
        return atk;
    }
    let total: i32 =
        atk.iter().map(|&m| crate::engine::damage::amount(g, Some(p), Some(m), d, epow(g, m).max(0))).ssum();
    if crate::engine::life::amount_kills(g, Some(p), d, total) {
        return atk; // lethal-ish: everyone goes
    }
    if combat_reserve(g, p).is_some() {
        // ninjutsu: every evasive enabler attacks
        let bl: Vec<PermId> =
            g.player(d).perms.iter().copied().filter(|&b| g.is_creature(b) && !g.perm(b).tapped).collect();
        let out: Vec<PermId> =
            atk.iter().copied().filter(|&a| evasive(g, a) || !bl.iter().any(|&b| can_block(g, b, a))).collect();
        return if out.is_empty() { atk } else { out };
    }
    let blockers = untapped_blockers(g, d);
    if blockers.is_empty() {
        return atk;
    }
    let mut keep = vec![];
    let mut risky = vec![];
    let mon = crate::impls::marchesa::monument_live(g, p); // Eldrazi Monument: an indestructible attacker never dies to a block
    for &a in &atk {
        let good = blockers
            .iter()
            .filter(|&&b| {
                can_block(g, b, a)
                    && (epow(g, b) >= etgh(g, a) || crate::engine::combat::deathtouch_bites(g, b))
                    && !(epow(g, a) >= etgh(g, b) || crate::engine::combat::deathtouch_bites(g, a))
            })
            .count();
        // (wither and infect put -1/-1 counters, which kill an indestructible attacker: a blocker that can block it with
        // power enough for them is a risk)
        let safe = mon
            && crate::engine::values::indestructible(g, a)
            && !blockers.iter().any(|&b| {
                can_block(g, b, a)
                    && (crate::engine::combat::kw(g, b, "infect") || crate::engine::combat::kw(g, b, "wither"))
                    && epow(g, b) >= etgh(g, a)
            });
        // a Tombspawn dies at its end step anyway: never held back
        if good > 0 && !crate::impls::marchesa::doomed(g, a) && !safe { risky.push(a) } else { keep.push(a) }
    }
    if risky.is_empty() {
        return atk;
    }
    // --- casual speed: the good blockers only (one that kills a risky attacker and survives it), not every creature
    // that can block one: each blocks a single attacker, so the rest of the risky ones get through
    let good_vs = |b: PermId, a: PermId| {
        can_block(g, b, a)
            && (epow(g, b) >= etgh(g, a) || crate::engine::combat::deathtouch_bites(g, b))
            && !(epow(g, a) >= etgh(g, b) || crate::engine::combat::deathtouch_bites(g, a))
    };
    let n_good_blockers = blockers.iter().filter(|&&b| risky.iter().any(|&a| good_vs(b, a))).count();
    if risky.len() > n_good_blockers + 1 {
        return atk; // they can't block everything
    }
    let mut out = keep;
    for a in risky {
        // a cheap token can still attack to push damage
        if g.perm(a).token && epow(g, a) <= 1 && out.len() >= 3 {
            out.push(a);
        }
    }
    if out.len() < atk.len() {
        crate::glog!(
            g,
            "      [{} holds back {} attacker(s) that would die to blocks]",
            g.player(p).name,
            atk.len() - out.len()
        );
    }
    out
}

/// pool_ai.ninja_defender_bonus: a ninjutsu deck attacks the player who can't block its evasive creatures
pub fn ninja_defender_bonus(g: &Game, p: PlayerId, q: PlayerId) -> f64 {
    if combat_reserve(g, p).is_none() {
        return 0.0;
    }
    let ev: Vec<PermId> = g
        .player(p)
        .perms
        .iter()
        .copied()
        .filter(|&m| g.is_creature(m) && !g.perm(m).sick && !g.perm(m).tapped && evasive(g, m))
        .collect();
    if ev.is_empty() {
        return 0.0;
    }
    let blockers = untapped_blockers(g, q);
    let open = ev.iter().filter(|&&a| !blockers.iter().any(|&b| can_block(g, b, a))).count();
    3.0 * open.min(2) as f64 - if open == 0 { 1.5 } else { 0.0 }
}

/// pool_ai.combat_reserve: mana to keep for the combat step: ninjutsu (Yuriko from the command zone, Ninjas in
/// hand) when an evasive attacker is ready. (generic, pips) or None.
pub fn combat_reserve(g: &Game, p: PlayerId) -> Option<(u32, String)> {
    let pl = g.player(p);
    let yuriko = &*g.db.get(pl.cmd).name == "Yuriko, the Tiger's Shadow";
    let costs = crate::cardcode::ninjutsu_costs(g, p);
    if !yuriko && costs.is_empty() {
        return None;
    }
    let ready = pl.perms.iter().any(|&m| {
        let x = g.perm(m);
        g.is_creature(m) && !x.sick && !x.tapped && !x.noatk && evasive(g, m)
    });
    if !ready {
        return None;
    }
    if yuriko && pl.cmd_in_zone {
        return Some((0, "UB".into()));
    }
    costs.into_iter().min_by_key(|x| x.0 + x.1.len() as u32)
}
