//! Song of the Dryads and Imprisoned in the Moon (`rules::transform_away`, kinds "forest" and "moon"): "enchanted
//! permanent is a land" is a continuous effect of the Aura. The permanent stays the same object; what it was is kept on
//! it (`Perm::land_was`) and comes back as soon as no such Aura is on it, however the last one went: destroyed, bounced,
//! phased out, or turned into something else itself. With two, the later one decides.

use crate::engine::zones::{Zone, leave, to_zone_card};
use crate::flow::Res;
use crate::ids::PermId;
use crate::state::{DataKey, Game, LandWas, PermData, Val};
use crate::sym::{Sym, intern};

/// the counters a permanent keeps through a change of its types
const COUNTERS: [DataKey; 6] =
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
    let (in_lands, in_perms) = (g.player(o).lands.contains(&m), g.player(o).perms.contains(&m));
    let fresh = g.perm(m).land_was.is_none();
    if fresh {
        let was = g.perm(m).clone();
        // an Aura that becomes a land is an Aura no longer: what it did ends
        if g.auras.contains(&m) {
            crate::impls::bulk_blue::kasmina_detach(g, m);
            crate::impls::garland_cards::coerce_detach(g, m);
            g.auras.retain(|&a| a != m);
        }
        g.perm_mut(m).land_was = Some(Box::new(LandWas { perm: was, in_lands, in_perms }));
    }
    let name = intern(&g.db.get(cd).name);
    let x = g.perm_mut(m);
    (x.cd, x.name) = (Some(cd), name);
    if fresh {
        let was = &x.land_was.as_ref().expect("just kept").perm;
        let card = was.phys.or(was.cd);
        let mut data = PermData::default();
        for k in COUNTERS {
            if let Some(v) = was.data.get(k) {
                data.set(k, v.clone());
            }
        }
        if !x.token {
            x.phys = card; // its card, which is what goes to another zone
        }
        x.data = data;
        (x.pow, x.tgh, x.eot_pt, x.loyalty, x.attached) = (0, 0, (0, 0), None, None);
        (x.fly, x.dt, x.vig, x.lifelink, x.warrior, x.army, x.noatk, x.neutered) =
            (false, false, false, false, false, false, false, false);
        (x.exc, x.under, x.before_copy, x.colors) = (Default::default(), None, None, crate::cards::Colors::NONE);
        x.ttypes.clear();
        x.eot_kw.clear();
    }
    if !lasting {
        x.land_was = None;
    }
    // listed among the lands alone
    if in_perms {
        g.player_mut(o).perms.retain(|&y| y != m);
    }
    if !in_lands {
        g.player_mut(o).lands.push(m);
    }
    g.hooks.retain(|&y| y != m);
    g.in_combat.retain(|&y| y != m);
    g.atk_targets.retain(|e| e.0 != m);
    g.bf_ver += 1;
    Ok(m)
}

/// a land animated until end of turn is the land again, with what was on the creature
fn end_animation(g: &mut Game, m: PermId) -> PermId {
    let Some(&Val::Land(l)) = g.perm(m).data.get(DataKey::Land) else { return m };
    let o = g.perm(m).owner;
    g.animated.retain(|e| e.1 != m);
    g.player_mut(o).perms.retain(|&y| y != m);
    g.player_mut(o).lands.retain(|&y| y != m);
    let (tapped, plus) = (g.perm(m).tapped, g.perm(m).plus);
    for i in 0..g.perms.len() {
        if g.perms[i].attached == Some(m) {
            g.perms[i].attached = Some(l);
        }
    }
    g.hooks.retain(|&y| y != m);
    g.perm_mut(m).on_bf = false;
    let x = g.perm_mut(l);
    (x.tapped, x.plus, x.on_bf) = (tapped, plus, true);
    g.player_mut(o).lands.push(l);
    l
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

/// h is itself again, with what happened to the permanent meanwhile (control, tapped, counters)
fn restore(g: &mut Game, h: PermId) -> Res {
    let Some(was) = g.perm_mut(h).land_was.take() else { return Ok(()) };
    let LandWas { perm: mut x, in_lands, in_perms } = *was;
    let cur = g.perm(h);
    x.sick = if cur.owner == x.owner { cur.sick && x.sick } else { cur.sick };
    (x.owner, x.tapped, x.plus, x.on_bf) = (cur.owner, cur.tapped, cur.plus, cur.on_bf);
    (x.attached, x.age) = (cur.attached, cur.age);
    for k in COUNTERS {
        match cur.data.get(k) {
            Some(v) => x.data.set(k, v.clone()),
            None => {
                x.data.remove(k);
            }
        }
    }
    let (o, cd, neutered) = (x.owner, x.cd, x.neutered);
    *g.perm_mut(h) = x;
    if !in_lands {
        g.player_mut(o).lands.retain(|&y| y != h);
    }
    if in_perms && !g.player(o).perms.contains(&h) {
        g.player_mut(o).perms.push(h);
    }
    if !neutered && cd.is_some_and(|c| g.registry.get(c).is_some_and(|i| i.live())) && !g.hooks.contains(&h) {
        g.hooks.push(h);
    }
    g.bf_ver += 1;
    crate::glog!(g, "    {} is itself again", g.perm(h).name);
    // an Aura that is an Aura again, on nothing: its owner's graveyard (704.5m)
    if g.perm(h).attached.is_none() && cd.is_some_and(|c| g.db.get(c).has_subtype("aura")) {
        leave(g, h)?;
        to_zone_card(g, h, Zone::Gy);
    }
    Ok(())
}
