//! Spells carried out by card code that have one target: what it may be, and the AI's choice. The target is taken as
//! the spell is cast (CR 601.2c), so it can be responded to and changed; the card's code reads it as it resolves.

use crate::cards::Colors;
use crate::cards::Types;
use crate::engine::values::{may_target, ptypes, pval, untargetable};
use crate::engine::zones::max_by;
use crate::human::Target;
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;

type Pick = (Option<PermId>, Option<PlayerId>);

/// what the spell c may target, for the cards whose tags don't say it. None: any other card
pub(crate) fn candidates(g: &Game, p: PlayerId, c: CardId) -> Option<Vec<Target>> {
    let cols = g.db.get(c).colors;
    let perms = |ok: &dyn Fn(PermId) -> bool| {
        g.players
            .iter()
            .filter(|q| q.alive)
            .flat_map(|q| q.perms.iter().chain(q.lands.iter().filter(|l| !q.perms.contains(l))).copied())
            .filter(|&m| g.perm(m).on_bf && !g.perm(m).phased && ok(m) && may_target(g, p, cols, m))
            .map(Target::Perm)
            .collect::<Vec<_>>()
    };
    let players = |own: bool| {
        g.players
            .iter()
            .filter(|q| q.alive && (own || q.id != p))
            .filter(|q| crate::engine::values::may_target_player(g, p, q.id, cols))
            .map(|q| Target::Player(q.id))
            .collect::<Vec<_>>()
    };
    Some(match &*g.db.get(c).name {
        "Bribery" | "Invoke Despair" | "End of the Hunt" | "Cornered by Black Mages" => players(false),
        "Gitaxian Probe" => players(true),
        "Flash Photography" | "Heat Shimmer" | "Molten Duplication" | "Electroduplicate"
            if crate::human::is_human(g, p) =>
        {
            crate::impls::t6_copies::person_copy_targets(g, p, c).into_iter().map(Target::Perm).collect()
        }
        // (a person's; the AI takes its best creature as the spell resolves)
        "Echocasting Symposium" => perms(&|m| g.is_creature(m) && g.player(p).perms.contains(&m)),
        "Rapier Wit" | "Drown in Ichor" => perms(&|m| g.is_creature(m)),
        "Flicker" => perms(&|m| !g.perm(m).token),
        // (the adventure faces carry no tags: their resolvers name what they take, `impls::faces`, `vivi_cards`)
        "Petty Theft" => crate::engine::removal::legal_targets(g, p, "bounce", "nl", false, Some(c))
            .into_iter()
            .map(Target::Perm)
            .collect(),
        "Embereth Blaze" => crate::human::choices::damage_targets(g, p, cols),
        "Sundering Eruption // Volcanic Fissure" => perms(&|m| ptypes(g, m).has(Types::LAND)),
        "Worldsoul's Rage" => {
            let mut t = perms(&|m| g.is_creature(m) || ptypes(g, m).has(Types::PLANESWALKER));
            t.extend(players(true));
            t
        }
        _ => return None,
    })
}

/// the AI's target for the spell c it is casting (x: the X chosen). Nothing for any other card, and nothing when it
/// sees nothing worth taking
pub(crate) fn ai_pick(g: &Game, p: PlayerId, c: CardId, x: i32) -> Pick {
    let best = |ok: &dyn Fn(PermId) -> bool| {
        let cands: Vec<PermId> = g
            .opps(p)
            .flat_map(|q| g.player(q).perms.clone())
            .filter(|&m| g.perm(m).on_bf && !g.perm(m).phased && !untargetable(g, m) && ok(m))
            .collect();
        max_by(&cands, |m| pval(g, m))
    };
    let threat = || {
        let opps: Vec<PlayerId> = g.opps(p).collect();
        max_by(&opps, |q| crate::engine::values::threat(g, p, q))
    };
    let perm = |m: Option<PermId>| (m, None);
    let player = |q: Option<PlayerId>| (None, q);
    match &*g.db.get(c).name {
        "Bribery" => player(crate::impls::galadriel::bribery_pick(g, p).0),
        "Invoke Despair" | "Cornered by Black Mages" | "Gitaxian Probe" => player(threat()),
        "End of the Hunt" => {
            let among = crate::engine::values::target_opponents(g, p, Colors::from_letters("B"));
            player(crate::impls::sheoldred::hunt_pick(g, &among).map(|x| x.0))
        }
        "Rapier Wit" => perm(crate::impls::blue_cards::stun_target(g, p)),
        "Drown in Ichor" => perm(crate::impls::t3_atraxa::ichor_target(g, p)),
        "Flicker" => perm(crate::impls::galadriel::flicker_target(g, p)),
        "Sundering Eruption // Volcanic Fissure" => perm(crate::impls::t45_winota::eruption_target(g, p).map(|x| x.1)),
        "Worldsoul's Rage" => match crate::impls::t3::best_any_pick(g, p, x, None) {
            _ if x <= 0 => (None, None),
            Some(crate::engine::choice::Tgt::Perm(m)) => perm(Some(m)),
            Some(crate::engine::choice::Tgt::Player(q)) => player(Some(q)),
            _ => (None, None),
        },
        "Baleful Mastery" => perm(best(&|m| g.is_creature(m) || ptypes(g, m).has(Types::PLANESWALKER))),
        "Damn" => perm(best(&|m| g.is_creature(m))),
        "Get Lost" => perm(best(&|m| ptypes(g, m).has(Types::ENCHANTMENT) || ptypes(g, m).has(Types::PLANESWALKER))),
        "Emerald Charm" => perm(best(&|m| {
            g.perm(m).cd.is_some_and(|c| {
                let d = g.db.get(c);
                d.types.has(Types::ENCHANTMENT) && !d.has_subtype("aura")
            })
        })),
        "Daydream" => perm(crate::impls::alela::daydream_target(g, p)),
        _ => (None, None),
    }
}
