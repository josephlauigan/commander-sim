//! Power Artifact ({U}{U} Aura, "Enchant artifact": activated abilities of the enchanted artifact cost {2} less to
//! activate, and can't be reduced to less than one mana).
//!
//! Modelled as a real Aura (`common::aura`, the spec below): its host is a target chosen as the spell is cast (an
//! artifact of any player, by its current types, an artifact creature such as Walking Ballista included), the spell is
//! checked again as it resolves and fizzles without ever entering when the target is gone, and the Aura falls with its
//! host (`common::aura_fall`). A person is asked "enchant which artifact?" before paying; the AI aims it at one of its
//! own artifacts: a Basalt Monolith, else a Grim Monolith, else the artifact with the largest reducible activated cost.
//!
//! The {2} reduction itself is `t45_urza_yawgmoth::act_cost` (the helper takes the activating permanent): every payment of
//! an activated ability of an artifact charges it for the permanent that activates (Forensic Gadgeteer's {1} each and {2}
//! for each Power Artifact on it, one floor of one mana): the compiled abilities (`dsl::ability_mana`), the Staff's draw
//! action, the hand-coded artifacts of the Karn deck for a person and the AI, equip, Thran Weaponry and the Keys. The loop
//! itself stays a gated shortcut (`loop_valid`, read by the combo ready check `combos::power_artifact` and by the person's
//! shortcut `human::abilities::pa_loop`): the table gets its window and the pieces are checked again after it.
//!
//! Not modelled (the card's status stays below Full): an {X} cost and a cost with a hybrid or Phyrexian symbol are never
//! reduced; a compiled ability of a permanent that is an artifact only through an effect keeps the printed-type check; a
//! host that stops being an artifact is not detached by a state-based action (the reduction simply stops counting it:
//! `count_on` checks the current type); the AI never pays Walking Ballista's {4}; the hand-coded artifacts of other decks
//! keep what they had (see the card note in `data/card_overrides.toml`).

use crate::cards::CardDb;
use crate::engine::values::{is_artifact_perm, pval};
use crate::engine::zones::max_by;
use crate::hooks::Registry;
use crate::ids::{PermId, PlayerId};
use crate::impls::common::{AURA, AuraSpec, Host, aura};
use crate::state::Game;

pub const NAME: &str = "Power Artifact";
/// the combo-catalogue entry of Power Artifact / Rings of Brighthearth with a Monolith
pub const COMBO: &str = "Power Artifact / Rings of Brighthearth + Monolith";

/// "Enchant artifact": its target is chosen as it is cast, and it may go on any player's artifact
static SPEC: AuraSpec = AuraSpec { target: "either", host: Host::Artifact, cast_target: true, ..AURA };

pub fn register(r: &mut Registry, db: &CardDb) -> Result<(), String> {
    aura(r, db, NAME, &SPEC)
}

fn name_of(g: &Game, m: PermId) -> &str {
    g.perm(m).ability_cd().map_or("", |c| &g.db.get(c).name)
}

/// m is a Power Artifact
pub fn is_aura(g: &Game, m: PermId) -> bool {
    name_of(g, m) == NAME
}

/// the Power Artifacts working on m: on the battlefield, not phased out, with their abilities (Tishana's Tidebinder
/// takes them away), attached to m
pub fn auras_on(g: &Game, m: PermId) -> Vec<PermId> {
    g.auras
        .iter()
        .copied()
        .filter(|&a| {
            let x = g.perm(a);
            x.on_bf && !x.phased && !x.neutered && x.attached == Some(m) && is_aura(g, a)
        })
        .collect()
}

/// how many {2} reductions m's activated abilities get: one per Power Artifact on it, while m is an artifact
pub fn count_on(g: &Game, m: PermId) -> u32 {
    if g.auras.is_empty() || !is_artifact_perm(g, m) {
        return 0;
    }
    auras_on(g, m).len() as u32
}

/// the mana the Power Artifacts on m save on an activation (printed `generic`), on top of Forensic Gadgeteer's: 0 with none.
/// For a threshold the AI sets above an activation's cost ("eight mana to untap and recast"): it moves down by this much
pub fn saved(g: &Game, p: PlayerId, m: PermId, generic: u32, colored: u32) -> u32 {
    use crate::impls::t45_urza_yawgmoth::{act_cost, artifact_cost};
    artifact_cost(g, p, generic, colored).saturating_sub(act_cost(g, p, m, generic, colored))
}

/// the generic cost to show for one of m's activated abilities in a label: the cost after the reductions when a Power
/// Artifact is on m, else the printed cost (a label with no Power Artifact is what it always was, Gadgeteer's included)
pub fn shown_cost(g: &Game, p: PlayerId, m: PermId, generic: u32, colored: u32) -> u32 {
    if count_on(g, m) == 0 { generic } else { crate::impls::t45_urza_yawgmoth::act_cost(g, p, m, generic, colored) }
}

/// the text a label of one of m's activated abilities ends with when a Power Artifact makes it cost less: only then (an
/// Aura on a Voltaic Key, or on an ability it cannot reduce, changes nothing and says nothing). `generic` is the printed
/// generic cost, `colored` the part that stays
pub fn label_note(g: &Game, p: PlayerId, m: PermId, generic: u32, colored: u32) -> &'static str {
    if saved(g, p, m, generic, colored) == 0 { "" } else { " (reduced by Power Artifact)" }
}

/// the most mana a Power Artifact would save on one of m's activated abilities: its compiled abilities' generic costs
/// (an {X} cost is never reduced), and the hand-coded ones the engine plays (Walking Ballista's {4} counter)
fn reducible(g: &Game, m: PermId) -> u32 {
    use crate::dsl::model::Ability;
    let Some(c) = g.perm(m).ability_cd() else { return 0 };
    let saved =
        |generic: u32, coloured: bool| generic - generic.saturating_sub(2).max(u32::from(!coloured).min(generic));
    let mut best = if &*g.db.get(c).name == "Walking Ballista" { saved(4, false) } else { 0 };
    for a in g.db.get(c).abilities.iter() {
        if let Ability::Activated { cost, .. } = a
            && cost.x.is_none()
            && let Some(mana) = cost.mana.as_deref()
        {
            let (generic, rest) = crate::engine::cast::parse_cost(mana);
            best = best.max(saved(generic, !rest.is_empty()));
        }
    }
    best
}

/// the artifact the AI aims Power Artifact at: a Basalt Monolith, else a Grim Monolith, else the one with the most to
/// save on its activated abilities (the more valuable one on a tie); an artifact that sacrifices itself for mana (Lotus
/// Petal, a Treasure) last
pub fn best_host(g: &Game, cands: &[PermId]) -> Option<PermId> {
    max_by(cands, |m| {
        let tier = match g.perm(m).ability_name(&g.db) {
            "Basalt Monolith" => 1000.0,
            "Grim Monolith" => 900.0,
            "Lotus Petal" | "Treasure" => -1000.0, // it sacrifices itself for mana: the Aura would go with it
            _ => 10.0 * f64::from(reducible(g, m)),
        };
        tier + 0.01 * pval(g, m)
    })
}

/// the untap cost of a Monolith: Basalt {3}, Grim {4}
fn untap_cost(g: &Game, mono: PermId) -> Option<u32> {
    match name_of(g, mono) {
        "Basalt Monolith" => Some(3),
        "Grim Monolith" => Some(4),
        _ => None,
    }
}

/// Power Artifact `pa` on p's Monolith `mono`: can the loop (tap for {C}{C}{C}, untap for the reduced cost, again) start
/// now, and how much mana from elsewhere does it take? `Some(0)` for an untapped Monolith (its own mana pays the first
/// untap), `Some(n)` for a tapped one (the untap's cost: Basalt {1}, Grim {2}); `None`: it cannot. The checks: the Aura is
/// working and attached to this Monolith; the Monolith is p's, an artifact, not phased out, not stripped of its
/// abilities, not locked (Collector Ouphe, Pithing Needle, Abeyance ...), able to tap (an animated Monolith that is
/// summoning sick cannot); and the reduced untap really costs less than the three mana it makes.
pub fn loop_valid(g: &Game, p: PlayerId, pa: PermId, mono: PermId) -> Option<u32> {
    let (a, m) = (g.perm(pa), g.perm(mono));
    if !(a.on_bf && !a.phased && !a.neutered && a.attached == Some(mono) && is_aura(g, pa)) {
        return None;
    }
    if !(m.on_bf && !m.phased && !m.neutered && m.owner == p && is_artifact_perm(g, mono)) {
        return None;
    }
    let base = untap_cost(g, mono)?;
    if crate::cardcode::ability_locked(g, mono, p) || crate::engine::combat::tap_sick(g, mono) {
        return None;
    }
    let untap = crate::impls::t45_urza_yawgmoth::act_cost(g, p, mono, base, 0);
    if untap >= 3 {
        return None; // no net mana
    }
    Some(if m.tapped { untap } else { 0 })
}
