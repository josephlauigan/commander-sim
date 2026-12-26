//! The effects that changed what a permanent is (CR 613): each with its source, its timestamp and its duration. What
//! the permanent is now (card types, creature type, colour, base power and toughness, abilities lost) is worked out
//! from that list, in timestamp order, over what it was before the first of them; when a source leaves, phases out or
//! loses the ability, or a duration ends, that effect's part ends and the rest still hold.
//!
//! Song of the Dryads and Imprisoned in the Moon, which make a land of it, keep their own record (`impls::land_auras`);
//! a face-down permanent keeps its own too (`galadriel::turn_face_up`).

use crate::cards::Types;
use crate::ids::{PermId, PlayerId};
use crate::state::{DataKey, Game, Perm, TurnStamp, Val};
use crate::sym::Sym;
use crate::tag::Tag;

/// what one effect says
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Oko: loses all abilities and is a green 3/3 Elk creature, its other card types kept
    Oko,
    /// Kenrith's Transformation: loses all abilities and is a green 3/3 Elk creature, no other card type
    Kenrith,
    /// Reprobation: loses all abilities and is a 0/1 Coward creature only
    Coward,
    /// Darksteel Mutation: an indestructible 0/1 Insect artifact creature, no other ability, card type or creature type
    Insect,
    /// Kasmina's Transmutation: loses all abilities, base 1/1
    Kasmina,
    /// Tishana's Tidebinder: loses all abilities for as long as the Tidebinder stays on the battlefield
    Bound,
    /// Tezzeret the Seeker: an artifact becomes an artifact creature with base 5/5, until end of turn
    Tezzeret,
}

impl Kind {
    fn loses_abilities(self) -> bool {
        self != Kind::Tezzeret
    }

    fn base(self) -> Option<(i32, i32)> {
        match self {
            Kind::Oko | Kind::Kenrith => Some((3, 3)),
            Kind::Coward | Kind::Insect => Some((0, 1)),
            Kind::Kasmina => Some((1, 1)),
            Kind::Tezzeret => Some((5, 5)),
            Kind::Bound => None,
        }
    }

    /// an Aura's static ability: it says nothing while the Aura is phased out or has lost its abilities
    fn is_static(self) -> bool {
        matches!(self, Kind::Kenrith | Kind::Coward | Kind::Insect | Kind::Kasmina)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Change {
    kind: Kind,
    source: Option<PermId>,
    /// its timestamp, on the clock permanents enter by (`Game::enter_no`)
    at: u32,
    /// it ends with this turn
    until: Option<TurnStamp>,
}

/// what the permanent was before the first change
#[derive(Debug, Clone, Copy, PartialEq)]
struct Was {
    pow: i32,
    tgh: i32,
    fly: bool,
    dt: bool,
    vig: bool,
    lifelink: bool,
    neutered: bool,
    indestr: bool,
    anim: bool,
}

/// what the changes in force make of it
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Now {
    /// its card types are these and no others (with `adds`)
    pub only: Option<Types>,
    /// card types it has besides its own
    pub adds: Types,
    /// its one creature type
    pub subtype: Option<Sym>,
    pub green: bool,
    /// the timestamp of the latest loss of all abilities
    pub lost_at: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Changes {
    list: Vec<Change>,
    was: Was,
    /// the timestamps of the changes in force when it was last worked out
    applied: Vec<u32>,
    now: Now,
}

/// what the changes on x make of it, if any are in force
pub fn now(x: &Perm) -> Option<&Now> {
    x.changes.as_deref().filter(|c| !c.applied.is_empty()).map(|c| &c.now)
}

/// `kind` happens to m, from `source` (None: it has no duration and no source to lose), now
pub fn apply(g: &mut Game, m: PermId, kind: Kind, source: Option<PermId>) {
    g.enter_no += 1;
    let at = g.enter_no;
    let until = (kind == Kind::Tezzeret).then(|| g.turn_stamp());
    let x = g.perm_mut(m);
    let was = Was {
        pow: x.pow,
        tgh: x.tgh,
        fly: x.fly,
        dt: x.dt,
        vig: x.vig,
        lifelink: x.lifelink,
        neutered: x.neutered,
        indestr: x.data.truthy(DataKey::Indestr),
        anim: x.data.truthy(DataKey::Anim),
    };
    let c =
        x.changes.get_or_insert_with(|| Box::new(Changes { list: vec![], was, applied: vec![], now: Now::default() }));
    c.list.push(Change { kind, source, at, until });
    if kind.loses_abilities() {
        // what was granted until end of turn before this is lost with the rest (all creature types is no ability)
        x.eot_kw.retain(|&k| k == "all types");
    }
    if !g.changed.contains(&m) {
        g.changed.push(m);
    }
    work_out(g, m);
}

/// every permanent with changes is worked out again: a source may have left, phased out or back in, a turn ended
pub fn settle(g: &mut Game) {
    if g.changed.is_empty() || g.cur_batch.is_some() {
        return; // (permanents leaving together: each keeps what it was as they left)
    }
    let mut i = 0;
    while i < g.changed.len() {
        let m = g.changed[i];
        let x = g.perm(m);
        if !x.on_bf {
            g.changed.remove(i);
            continue;
        }
        if !x.phased {
            work_out(g, m);
        }
        if g.perm(m).changes.is_none() {
            g.changed.remove(i);
        } else {
            i += 1;
        }
    }
}

/// m's printed face changed under the changes (turned face up): `set` says what it is without them
pub fn rebase(g: &mut Game, m: PermId, pow: i32, tgh: i32) {
    let Some(c) = g.perm_mut(m).changes.as_deref_mut() else { return };
    (c.was.pow, c.was.tgh, c.was.neutered) = (pow, tgh, false);
    c.applied.clear();
    work_out(g, m);
}

fn ended(g: &Game, m: PermId, ch: &Change) -> bool {
    if ch.until.is_some_and(|t| t != g.turn_stamp()) {
        return true;
    }
    let Some(s) = ch.source else { return false };
    let x = g.perm(s);
    !x.on_bf
        || ch.kind == Kind::Bound && x.phased // 702.26e: "for as long as" ends as it phases out
        || ch.kind.is_static() && x.attached.is_some_and(|h| h != m)
        // the source became a basic land itself (Song of the Dryads on an Aura): it is no Aura any more
        || ch.kind.is_static() && x.land_was.is_some()
}

fn in_force(g: &Game, ch: &Change) -> bool {
    !ch.kind.is_static() || ch.source.is_none_or(|s| !g.perm(s).phased && !g.perm(s).neutered)
}

fn work_out(g: &mut Game, m: PermId) {
    let Some(mut c) = g.perm_mut(m).changes.take() else { return };
    c.list.retain(|ch| !ended(g, m, ch));
    let active: Vec<Change> = c.list.iter().copied().filter(|ch| in_force(g, ch)).collect();
    let stamps: Vec<u32> = active.iter().map(|ch| ch.at).collect();
    if stamps == c.applied {
        let keep = !c.list.is_empty();
        g.perm_mut(m).changes = keep.then_some(c);
        return;
    }
    let mut n = Now::default();
    let creature = Types::CREATURE;
    let mut insect = false; // the last loss of abilities also grants indestructible
    for ch in &active {
        match ch.kind {
            Kind::Oko => {
                n.adds = n.adds.union(creature);
                n.subtype = Some("elk");
                n.green = true;
            }
            Kind::Kenrith => {
                (n.only, n.adds) = (Some(creature), Types::default());
                n.subtype = Some("elk");
                n.green = true;
            }
            Kind::Coward => {
                (n.only, n.adds) = (Some(creature), Types::default());
                n.subtype = Some("coward");
            }
            Kind::Insect => {
                (n.only, n.adds) = (Some(Types::union(Types::ARTIFACT, creature)), Types::default());
                n.subtype = Some("insect");
            }
            Kind::Tezzeret => n.adds = n.adds.union(Types::union(Types::ARTIFACT, creature)),
            Kind::Kasmina | Kind::Bound => {}
        }
        if ch.kind.loses_abilities() {
            n.lost_at = Some(ch.at);
            insect = ch.kind == Kind::Insect;
        }
    }
    let lost = n.lost_at.is_some();
    let was = c.was;
    let had_lost = g.perm(m).neutered;
    let (pow, tgh) = active.iter().rev().find_map(|ch| ch.kind.base()).unwrap_or((was.pow, was.tgh));
    let x = g.perm_mut(m);
    (x.pow, x.tgh) = (pow, tgh);
    x.neutered = was.neutered || lost;
    if lost {
        (x.fly, x.dt, x.vig, x.lifelink) = (false, false, false, false);
    } else {
        // (what was granted since stays)
        (x.fly, x.dt, x.vig, x.lifelink) =
            (x.fly || was.fly, x.dt || was.dt, x.vig || was.vig, x.lifelink || was.lifelink);
    }
    let indestr = if lost { insect } else { was.indestr };
    if indestr {
        x.data.set(DataKey::Indestr, Val::Bool(true));
    } else {
        x.data.remove(DataKey::Indestr);
    }
    if was.anim || active.iter().any(|ch| ch.kind == Kind::Tezzeret) {
        x.data.set(DataKey::Anim, Val::Bool(true));
    } else {
        x.data.remove(DataKey::Anim);
    }
    if n.subtype.is_some() {
        x.data.set(DataKey::Elk, Val::Bool(true)); // remade into another creature
    } else {
        x.data.remove(DataKey::Elk);
    }
    c.now = n;
    c.applied = stamps;
    let keep = !c.list.is_empty();
    x.changes = keep.then_some(c);
    if had_lost && !x.neutered {
        // it is itself again: its card code is heard again (no enters trigger)
        let live = x.cd.is_some_and(|c| g.registry.get(c).is_some_and(|i| i.live()));
        if live && !g.hooks.contains(&m) {
            g.hooks.push(m);
        }
    }
    if g.perm(m).changes.as_deref().is_some_and(|c| c.now.adds.has(creature))
        && g.player(g.perm(m).owner).lands.contains(&m)
    {
        g.land_creatures = true; // an artifact land made a creature is listed with the lands
    }
    g.bf_ver += 1;
}

/// does m's loss of abilities also take what the static ability of `source` grants? It does when the source's timestamp
/// is older than the loss (CR 613.7). An Equipment's timestamp is when it was last attached, which is not kept, so it
/// always grants
pub fn shadowed(g: &Game, m: PermId, source: PermId) -> bool {
    let Some(at) = now(g.perm(m)).and_then(|n| n.lost_at) else { return false };
    g.perm(source).born < at && !crate::impls::cloud::is_equipment(g, source)
}

/// is what p's permanents with tag t grant the others still given to m? One of them is newer than m's loss of
/// abilities, or m has lost none
pub fn still_given(g: &Game, p: PlayerId, m: PermId, t: Tag) -> bool {
    crate::engine::values::find(g, p, t).iter().any(|&s| !shadowed(g, m, s))
}
