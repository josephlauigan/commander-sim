//! Song of the Dryads and Imprisoned in the Moon (`rules::transform_away`, kinds "forest" and "moon"): "enchanted
//! permanent is a land" is a continuous effect of the Aura. The permanent stays the same object; what it was is kept on
//! it (`Perm::land_was`) and comes back as soon as no such Aura is on it, however the last one went: destroyed, bounced,
//! phased out, or turned into something else itself. With two, the later one decides.

use crate::engine::control::relist;
use crate::engine::hooks::leave_hook_is_trigger;
use crate::engine::refs::{move_refs, retarget};
use crate::engine::zones::{Zone, leave, stands_for, to_zone_card};
use crate::flow::Res;
use crate::hooks::Event;
use crate::ids::{PermId, PlayerId};
use crate::state::{DataKey, Game, LandWas, PermData, Val};
use crate::sym::{Sym, intern};

/// the counters a permanent keeps through a change of its types
pub(crate) const COUNTERS: [DataKey; 6] =
    [DataKey::Counters, DataKey::Charge, DataKey::Stun, DataKey::Oil, DataKey::Vanish, DataKey::Finality];

/// Imprisoned in the Moon makes a colourless land with "{T}: Add {C}" (a Wastes), Song of the Dryads a Forest
fn face(kind: &str) -> &'static str {
    if kind == "moon" { "Wastes" } else { "Forest" }
}

/// permanent m becomes the land of this kind; `lasting`: an Aura holds it there, so what it was is kept. The result is
/// the permanent that is the land: m, or the land an animating m stood in for.
pub fn make_land(g: &mut Game, m: PermId, kind: Sym, lasting: bool) -> Res<PermId> {
    let m = end_animation(g, m);
    if g.perm(m).data.truthy(DataKey::Bestow) {
        crate::cardcode::bestow_fall(g, m)?;
    }
    let cd = g.db.id(face(kind)).expect("Forest and Wastes are in the card database");
    let o = g.perm(m).owner;
    let fresh = g.perm(m).land_was.is_none();
    if fresh {
        // an Aura that becomes a land is an Aura no longer: what it did ends
        if g.auras.contains(&m) {
            crate::impls::garland_cards::coerce_detach(g, m);
            crate::impls::galadriel::abduction_detach(g, m);
            g.auras.retain(|&a| a != m);
        }
        unpair(g, m); // a land is paired with nothing, and the pair does not come back (702.95)
        let mut was = crate::engine::remade::unchanged(g, m);
        was.changes = None; // the current object owns the one continuous-effect list
        let x = g.perm_mut(m);
        x.land_was = Some(Box::new(LandWas { perm: was }));
    }
    let name = intern(&g.db.get(cd).name);
    let x = g.perm_mut(m);
    (x.cd, x.name) = (Some(cd), name);
    if fresh {
        let was = &x.land_was.as_ref().expect("just kept").perm;
        let card = was.phys.or(was.cd);
        let mut data = PermData::default();
        for k in COUNTERS.into_iter().chain([DataKey::SpiderDamage]) {
            if let Some(v) = was.data.get(k) {
                data.set(k, v.clone());
            }
        }
        data.set(DataKey::In, Val::Bool(true)); // it did not enter: no landfall
        if !x.token {
            x.phys = card; // its card, which is what goes to another zone
        }
        x.data = data;
        (x.pow, x.tgh, x.loyalty, x.attached) = (0, 0, None, None);
        (x.fly, x.dt, x.vig, x.lifelink, x.warrior, x.army, x.noatk, x.neutered) =
            (false, false, false, false, false, false, false, false);
        (x.exc, x.under, x.before_copy, x.colors) = (Default::default(), None, None, crate::cards::Colors::NONE);
        x.ttypes.clear();
    }
    if !lasting {
        x.land_was = None;
    }
    let source = g.rem_src.or_else(|| g.land_auras.iter().rev().find(|e| e.1 == m && e.2 == kind).map(|e| e.0));
    crate::engine::remade::land(g, m, kind == "forest", source);
    relist(g, m); // listed among the lands alone
    g.hooks.retain(|&y| y != m);
    out_of_combat(g, m);
    retype(g, o);
    Ok(m)
}

/// m's soulbond pair ends for good
fn unpair(g: &mut Game, m: PermId) {
    let Some(Val::Perm(other)) = g.perm_mut(m).data.remove(DataKey::Soulbond) else { return };
    if g.perm(other).data.get(DataKey::Soulbond) == Some(&Val::Perm(m)) {
        g.perm_mut(other).data.remove(DataKey::Soulbond);
    }
}

/// p's permanents changed types: the static animations that count them are redone
fn retype(g: &mut Game, p: PlayerId) {
    if g.field(p).iter().any(|&m| g.printed(m).ability_cd().is_some_and(|c| &*g.db.get(c).name == "Starfield of Nyx")) {
        crate::impls::partials::starfield_update(g, p);
    }
}

/// Permanent m has left the battlefield. What lasts "until it leaves" or "for as long as it remains there" ends, though m
/// may be a land by then and have no abilities (its leave hooks are gone with them); what its card would trigger on
/// leaving, it does not have. Called by `zones::leave`, and by `sync` for a land that went another way.
pub fn left(g: &mut Game, m: PermId) -> Res {
    let host = g.perm(m).land_was.is_some();
    if host {
        if !g.land_auras.iter().any(|e| e.1 == m) {
            return Ok(()); // done
        }
        g.land_auras.retain(|e| e.1 != m);
    }
    g.as_it_was(m, |g| {
        let imp = g.perm(m).ability_cd().and_then(|c| g.registry.get(c).copied()).filter(|i| i.leaves.is_some());
        if let Some(imp) = imp {
            if host && !leave_hook_is_trigger(&imp, Event::Leaves) {
                (imp.leaves.expect("just filtered"))(g, m, m)?;
            }
        } else if crate::dsl::exiles_until_it_leaves(g, m) {
            crate::impls::common::oring_return(g, m)?;
        }
        if host && g.perm(m).token {
            crate::impls::karn_cards::ugin_token_left(g, m);
        }
        crate::impls::t0_anikthea::calix_link_left(g, m) // Calix's -3 link
    })?;
    crate::impls::common::end_exile_durations(g, m)?; // (whatever m's card is by now)
    if host && !g.control_links.is_empty() {
        crate::engine::control::end_links(g);
    }
    Ok(())
}

/// An animated land stops being a creature (the turn after, or as an Aura makes it a land): the land is the same object,
/// so it keeps what happened to the creature (control, tapped, phasing, counters, marks, what is attached to it) and
/// every reference to the creature names the land (`engine::refs::move_refs`). It is out of combat (506.4) and unpaired
/// (702.95e). Returns the land (`m` itself if it stands in for no land).
pub fn end_animation(g: &mut Game, m: PermId) -> PermId {
    let Some(l) = stands_for(g, m) else { return m };
    crate::engine::remade::take_back(g, m, "animation");
    let o = g.perm(m).owner;
    g.animated.retain(|e| e.1 != m);
    out_of_combat(g, m);
    unpair(g, m);
    let mut c = g.perm(m).clone();
    if c.changes.is_some() {
        c.data = crate::engine::remade::unchanged(g, m).data; // what the changes wrote goes with them, not as data
    }
    g.player_mut(o).perms.retain(|&y| y != m);
    g.hooks.retain(|&y| y != m);
    g.perm_mut(m).on_bf = false;
    let mut data = c.data;
    data.remove(DataKey::Land);
    data.remove(DataKey::DruidClass);
    g.perm_mut(m).data = PermData::default();
    move_refs(g, m, l, true);
    let x = g.perm_mut(l);
    (x.owner, x.orig, x.tapped, x.sick, x.phased) = (o, c.orig, c.tapped, c.sick, c.phased);
    (x.plus, x.age, x.eot_pt, x.eot_kw, x.on_bf) = (c.plus, c.age, c.eot_pt, c.eot_kw, true);
    x.data.set_all(data);
    relist(g, l);
    retarget(g, m, l, true);
    crate::engine::remade::carry(g, m, l); // what had changed the creature goes on with the land, the same object
    l
}

/// 506.4: m, which stops or starts being a creature, is no longer attacking or blocking
pub fn out_of_combat(g: &mut Game, m: PermId) {
    g.in_combat.retain(|&y| y != m);
    g.blocking.retain(|&y| y != m);
    g.new_attackers.retain(|&y| y != m);
    g.atk_targets.retain(|e| e.0 != m);
    g.human_walker_atk.retain(|e| e.0 != m && e.1 != m);
}

/// the permanents an Aura made a land, each with what the Auras on it say now. Cheap when there are none.
pub fn sync(g: &mut Game) -> Res {
    if g.land_auras.is_empty() {
        return Ok(());
    }
    let mut hosts: Vec<PermId> = vec![];
    for &(_, h, _) in &g.land_auras {
        if !hosts.contains(&h) {
            hosts.push(h);
        }
    }
    // a land that left (not one a creature stands in for): what it held or anchored ends with it
    for &h in &hosts {
        if !g.perm(h).on_bf && g.perm(h).land_was.is_some() && !g.animated.iter().any(|a| a.2 == h) {
            left(g, h)?;
        }
    }
    let mut list = std::mem::take(&mut g.land_auras);
    list.retain(|&(a, _, _)| g.perm(a).on_bf);
    g.land_auras = list;
    for h in hosts {
        if !g.perm(h).on_bf || g.perm(h).phased {
            continue; // (a land that left, or one a creature stands in for, stays as it is)
        }
        let want = g.land_auras.iter().rev().find(|&&(a, t, _)| {
            let x = g.perm(a);
            t == h && !x.phased && x.land_was.is_none() && x.attached == Some(h)
        });
        match want.map(|e| e.2) {
            Some(kind) => {
                if g.perm(h).land_was.is_none() || g.perm(h).cd != g.db.id(face(kind)) {
                    make_land(g, h, kind, true)?;
                }
            }
            None => restore(g, h)?,
        }
    }
    Ok(())
}

/// h is itself again, with what happened to the permanent meanwhile (control, tapped, counters, age, later marks)
fn restore(g: &mut Game, h: PermId) -> Res {
    let Some(was) = g.perm_mut(h).land_was.take() else { return Ok(()) };
    let mut x = was.perm;
    let cur = g.perm(h).clone();
    (x.owner, x.tapped, x.plus, x.on_bf) = (cur.owner, cur.tapped, cur.plus, cur.on_bf);
    (x.sick, x.attached, x.age, x.phased) = (cur.sick, cur.attached, cur.age, cur.phased);
    // the counters are the permanent's own all along; a mark made while it was a land stays on it
    for k in COUNTERS {
        x.data.remove(k);
    }
    x.data.set_all(cur.data);
    x.eot_pt = cur.eot_pt;
    x.eot_kw = cur.eot_kw;
    let meanwhile = cur.changes;
    let (o, cd, neutered) = (x.owner, x.cd, x.neutered);
    *g.perm_mut(h) = x;
    if let Some(c) = meanwhile {
        // (changed as a land, by way of an animation)
        crate::engine::remade::adopt(g, h, c);
    }
    relist(g, h);
    if !neutered && cd.is_some_and(|c| g.registry.get(c).is_some_and(|i| i.live())) && !g.hooks.contains(&h) {
        g.hooks.push(h);
    }
    retype(g, o);
    crate::glog!(g, "    {} is itself again", g.perm(h).name);
    crate::engine::remade::resume(g, h); // what had changed it: what ended meanwhile is over
    // an Aura that is an Aura again, on nothing: its owner's graveyard (704.5m)
    if g.perm(h).attached.is_none() && cd.is_some_and(|c| g.db.get(c).has_subtype("aura")) {
        leave(g, h)?;
        to_zone_card(g, h, Zone::Gy);
    }
    Ok(())
}
