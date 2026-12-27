//! The effects that changed what a permanent is (CR 613): each with its source, its timestamp and its duration. What
//! the permanent is now (card types, creature type, colour, base power and toughness, abilities lost) is worked out
//! from that list, in timestamp order, over what it was before the first of them; when a source leaves, phases out or
//! loses the ability, or a duration ends, that effect's part ends and the rest still hold.
//!
//! Song of the Dryads and Imprisoned in the Moon, which make a land of it, keep their own record (`impls::land_auras`);
//! a face-down permanent keeps its own too (`galadriel::turn_face_up`).
//!
//! While a permanent has changes, its fields say what the changes make of it, and what it is without them is kept
//! (`Base`). So nothing writes those fields directly: what is its own (a transformation, a crewed Vehicle, a static
//! ability of its own, a counter's grant on an unchanged permanent) goes through `under`, and what another effect
//! gives it (with its own timestamp, maybe for this turn only) through `give`.

use crate::cards::Types;
use crate::ids::{PermId, PlayerId};
use crate::state::{DataKey, Game, Perm, Val};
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
    /// Infinite Coursework: loses all abilities and doesn't untap during its controller's untap step
    Coursework,
    /// Tishana's Tidebinder: loses all abilities for as long as the Tidebinder stays on the battlefield
    Bound,
    /// Final Showdown: loses all abilities until end of turn
    Showdown,
    /// Vraska, Betrayal's Sting: a Treasure artifact with the Treasure's mana ability, no other card type or ability
    Treasure,
    /// Tezzeret the Seeker: an artifact becomes an artifact creature with base 5/5, until end of turn
    Tezzeret,
    /// Coerced to Kill: base 1/1 with deathtouch, for as long as the Aura is on it
    Coerced,
    /// something given or animated (`give`): no loss, no type but creature
    Gift(Gift),
}

/// what an effect gives a permanent: abilities (the flags the engine keeps on it), a base size, creature-ness
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Gift {
    pub pt: Option<(i32, i32)>,
    pub fly: bool,
    pub dt: bool,
    pub vig: bool,
    pub lifelink: bool,
    pub indestr: bool,
    pub anim: bool,
}

impl Gift {
    pub const DEATHTOUCH: Gift = Gift { dt: true, ..Gift::NONE };
    pub const FLYING: Gift = Gift { fly: true, ..Gift::NONE };
    pub const INDESTRUCTIBLE: Gift = Gift { indestr: true, ..Gift::NONE };
    pub const VIGILANCE: Gift = Gift { vig: true, ..Gift::NONE };
    pub const NONE: Gift =
        Gift { pt: None, fly: false, dt: false, vig: false, lifelink: false, indestr: false, anim: false };

    fn onto(self, b: &mut Base) {
        if let Some(pt) = self.pt {
            (b.pow, b.tgh) = pt;
        }
        b.fly |= self.fly;
        b.dt |= self.dt;
        b.vig |= self.vig;
        b.lifelink |= self.lifelink;
        b.indestr |= self.indestr;
        b.anim |= self.anim;
    }
}

impl Kind {
    fn loses_abilities(self) -> bool {
        !matches!(self, Kind::Tezzeret | Kind::Coerced | Kind::Gift(_))
    }

    fn base(self) -> Option<(i32, i32)> {
        match self {
            Kind::Oko | Kind::Kenrith => Some((3, 3)),
            Kind::Coward | Kind::Insect => Some((0, 1)),
            Kind::Kasmina | Kind::Coerced => Some((1, 1)),
            Kind::Tezzeret => Some((5, 5)),
            Kind::Gift(g) => g.pt,
            Kind::Bound | Kind::Showdown | Kind::Coursework | Kind::Treasure => None,
        }
    }

    /// an Aura's static ability: it says nothing while the Aura is phased out or has lost its abilities
    fn is_static(self) -> bool {
        matches!(self, Kind::Kenrith | Kind::Coward | Kind::Insect | Kind::Kasmina | Kind::Coursework | Kind::Coerced)
    }

    fn until_end_of_turn(self) -> bool {
        matches!(self, Kind::Tezzeret | Kind::Showdown)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Change {
    kind: Kind,
    source: Option<PermId>,
    /// its timestamp, on the clock permanents enter by (`Game::enter_no`)
    at: u32,
    /// it ends with this turn
    eot: bool,
    /// the name `take_back` ends a gift by
    tag: &'static str,
}

/// what a permanent is without the changes: what a card's own hooks, costs and transformations write
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Base {
    pub pow: i32,
    pub tgh: i32,
    pub fly: bool,
    pub dt: bool,
    pub vig: bool,
    pub lifelink: bool,
    pub neutered: bool,
    pub indestr: bool,
    pub anim: bool,
}

impl Base {
    fn of(x: &Perm) -> Base {
        Base {
            pow: x.pow,
            tgh: x.tgh,
            fly: x.fly,
            dt: x.dt,
            vig: x.vig,
            lifelink: x.lifelink,
            neutered: x.neutered,
            indestr: x.data.truthy(DataKey::Indestr),
            anim: x.data.truthy(DataKey::Anim),
        }
    }

    /// put it on x, which now reads `from`: only what differs is written
    fn write(self, x: &mut Perm, from: Base) {
        (x.pow, x.tgh) = (self.pow, self.tgh);
        (x.fly, x.dt, x.vig, x.lifelink, x.neutered) = (self.fly, self.dt, self.vig, self.lifelink, self.neutered);
        for (key, is, was) in [(DataKey::Indestr, self.indestr, from.indestr), (DataKey::Anim, self.anim, from.anim)] {
            if is && !was {
                x.data.set(key, Val::Bool(true));
            } else if was && !is {
                x.data.remove(key);
            }
        }
    }
}

/// what the changes in force make of it
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Now {
    /// its card types are these and no others (with `adds`)
    pub only: Option<Types>,
    /// card types it has besides its own
    pub adds: Types,
    /// its one creature type (Vraska's: its one artifact type)
    pub subtype: Option<Sym>,
    pub green: bool,
    /// the timestamp of the latest loss of all abilities
    pub lost_at: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Changes {
    list: Vec<Change>,
    was: Base,
    /// the keywords until end of turn a loss took: back if the loss ends before the turn does
    held_kw: Vec<Sym>,
    /// the timestamps of the changes in force when it was last worked out
    applied: Vec<u32>,
    now: Now,
    /// the list or what is under it changed since
    dirty: bool,
}

/// what the changes on x make of it, if any are in force
pub fn now(x: &Perm) -> Option<&Now> {
    x.changes.as_deref().filter(|c| !c.applied.is_empty()).map(|c| &c.now)
}

/// is m a Treasure by Vraska, Betrayal's Sting: it has the Treasure's mana ability and no other
pub fn is_treasure(g: &Game, m: PermId) -> bool {
    now(g.perm(m)).is_some_and(|n| n.subtype == Some("treasure"))
}

/// Vraska's -2 on m: it becomes a Treasure artifact with no other card type or ability, for good
pub fn make_treasure(g: &mut Game, m: PermId) {
    apply(g, m, Kind::Treasure, None);
    let p = g.perm(m).owner;
    if g.player(p).perms.contains(&m) {
        g.player_mut(p).lands.retain(|&l| l != m); // (a land creature is no land any more)
    }
}

/// did m lose all abilities after the timestamp `at`? What was given to it then is lost with the rest (CR 613.7)
pub fn lost_since(g: &Game, m: PermId, at: u32) -> bool {
    now(g.perm(m)).and_then(|n| n.lost_at).is_some_and(|lost| at < lost)
}

/// a new timestamp on the clock the changes and the permanents share
pub fn stamp(g: &mut Game) -> u32 {
    g.enter_no += 1;
    g.enter_no
}

/// `kind` happens to m, from `source` (None: it has no duration and no source to lose), now
pub fn apply(g: &mut Game, m: PermId, kind: Kind, source: Option<PermId>) {
    push(g, m, kind, source, kind.until_end_of_turn(), "");
}

/// an effect gives m `gift`, now: until end of turn if `eot` (`tag` names it for `take_back`)
pub fn give(g: &mut Game, m: PermId, gift: Gift, eot: bool, tag: &'static str) {
    if !eot && g.printed(m).changes.is_none() {
        under(g, m, |b| gift.onto(b));
    } else {
        push(g, m, Kind::Gift(gift), None, eot, tag);
    }
}

/// the gifts to m named `tag` end
pub fn take_back(g: &mut Game, m: PermId, tag: &str) {
    let Some(c) = g.printed_mut(m).changes.as_deref_mut() else { return };
    let n = c.list.len();
    c.list.retain(|ch| ch.tag != tag);
    if c.list.len() != n {
        c.dirty = true;
        rework(g, m);
    }
}

/// what `source` made of m ends
pub fn end_from(g: &mut Game, m: PermId, source: PermId) {
    let Some(c) = g.printed_mut(m).changes.as_deref_mut() else { return };
    let n = c.list.len();
    c.list.retain(|ch| ch.source != Some(source));
    if c.list.len() != n {
        c.dirty = true;
        rework(g, m);
    }
}

fn push(g: &mut Game, m: PermId, kind: Kind, source: Option<PermId>, eot: bool, tag: &'static str) {
    let at = stamp(g);
    let x = g.printed_mut(m);
    let was = Base::of(x);
    let c = x.changes.get_or_insert_with(|| {
        Box::new(Changes { list: vec![], was, held_kw: vec![], applied: vec![], now: Now::default(), dirty: false })
    });
    c.list.push(Change { kind, source, at, eot, tag });
    c.dirty = true;
    if kind.loses_abilities() {
        // what was granted until end of turn before this is lost with the rest (all creature types is no ability)
        c.held_kw.extend(x.eot_kw.iter().copied().filter(|&k| k != "all types"));
        x.eot_kw.retain(|&k| k == "all types");
    }
    if !g.changed.contains(&m) {
        g.changed.push(m);
    }
    rework(g, m);
}

/// work m out again now, unless an Aura made a land of it (`land_auras::restore` does it then)
fn rework(g: &mut Game, m: PermId) {
    if g.perm(m).land_was.is_none() {
        work_out(g, m);
    }
}

/// what m is without the changes
pub fn base(g: &Game, m: PermId) -> Base {
    let x = g.printed(m);
    x.changes.as_deref().map_or_else(|| Base::of(x), |c| c.was)
}

/// m as it is without the changes: what a copy takes its values from
pub fn unchanged(g: &Game, m: PermId) -> Perm {
    let mut x = g.printed(m).clone();
    if let Some(c) = x.changes.take() {
        let from = Base::of(&x);
        c.was.write(&mut x, from);
        x.data.remove(DataKey::Elk);
        x.eot_kw.extend(c.held_kw.iter().copied());
    }
    x
}

/// write what is m's own, under whatever changed it: a transformation, a crewed Vehicle, its own static ability, the
/// end of an effect that was given while nothing had changed it
pub fn under(g: &mut Game, m: PermId, f: impl FnOnce(&mut Base)) {
    let x = g.printed_mut(m);
    if let Some(c) = x.changes.as_deref_mut() {
        let before = c.was;
        f(&mut c.was);
        if c.was != before {
            c.dirty = true;
            rework(g, m);
        }
    } else {
        let before = Base::of(x);
        let mut after = before;
        f(&mut after);
        if after != before {
            after.write(x, before);
            g.bf_ver += 1;
        }
    }
}

/// a new turn: what lasted until the end of the last one is over (`turn::new_turn_marks`; `settle` then works it out)
pub fn turn_ended(x: &mut Perm) {
    let Some(c) = x.changes.as_deref_mut() else { return };
    let n = c.list.len();
    c.list.retain(|ch| !ch.eot);
    c.dirty |= c.list.len() != n;
    c.held_kw.clear();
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

/// m was made a land for a while (`land_auras`) and is itself again, what changed it with it
pub fn resume(g: &mut Game, m: PermId) {
    let Some(c) = g.perm_mut(m).changes.as_deref_mut() else { return };
    c.dirty = true;
    if !g.changed.contains(&m) {
        g.changed.push(m);
    }
    work_out(g, m);
}

/// the changes of `from`, the creature an animated land stood in as, go on with the land `to`, the same object
pub fn carry(g: &mut Game, from: PermId, to: PermId) {
    let Some(c) = g.perm_mut(from).changes.take() else { return };
    adopt(g, to, c);
}

/// m takes on the changes `c` besides its own, in timestamp order
pub fn adopt(g: &mut Game, m: PermId, mut c: Box<Changes>) {
    c.applied.clear();
    c.dirty = true;
    let x = g.printed_mut(m);
    match x.changes.as_deref_mut() {
        Some(own) => {
            own.list.extend(c.list);
            own.list.sort_by_key(|ch| ch.at);
            own.held_kw.extend(c.held_kw);
            own.dirty = true;
        }
        None => {
            c.was = Base::of(x); // under them it is m as it is: its own size, no animation
            x.changes = Some(c);
        }
    }
    if !g.changed.contains(&m) {
        g.changed.push(m);
    }
    rework(g, m);
}

fn ended(g: &Game, m: PermId, ch: &Change) -> bool {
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
    if stamps == c.applied && !c.dirty {
        let keep = !c.list.is_empty();
        g.perm_mut(m).changes = keep.then_some(c);
        return;
    }
    c.dirty = false;
    let mut n = Now::default();
    let creature = Types::CREATURE;
    let mut b = c.was;
    let mut remade = false; // into another creature
    // in timestamp order: a loss takes what was given before it, what is given after it stays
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
            Kind::Treasure => {
                (n.only, n.adds) = (Some(Types::ARTIFACT), Types::default());
                n.subtype = Some("treasure");
                b.anim = false;
            }
            Kind::Tezzeret => {
                n.adds = n.adds.union(Types::union(Types::ARTIFACT, creature));
                b.anim = true;
            }
            Kind::Gift(gift) if gift.anim => n.adds = n.adds.union(creature),
            Kind::Coerced => b.dt = true,
            Kind::Kasmina | Kind::Bound | Kind::Showdown | Kind::Coursework | Kind::Gift(_) => {}
        }
        if ch.kind.loses_abilities() {
            n.lost_at = Some(ch.at);
            (b.fly, b.dt, b.vig, b.lifelink, b.neutered) = (false, false, false, false, true);
            b.indestr = ch.kind == Kind::Insect;
        }
        if let Some(pt) = ch.kind.base() {
            (b.pow, b.tgh) = pt;
        }
        if let Kind::Gift(gift) = ch.kind {
            gift.onto(&mut b);
        }
        remade |= matches!(ch.kind, Kind::Oko | Kind::Kenrith | Kind::Coward | Kind::Insect);
    }
    let had_lost = g.perm(m).neutered;
    let x = g.perm_mut(m);
    let from = Base::of(x);
    b.write(x, from);
    if remade {
        x.data.set(DataKey::Elk, Val::Bool(true));
    } else {
        x.data.remove(DataKey::Elk);
    }
    if n.lost_at.is_none() {
        for k in c.held_kw.drain(..) {
            if !x.eot_kw.contains(&k) {
                x.eot_kw.push(k);
            }
        }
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
/// is older than the loss (CR 613.7): when it entered, or, for an Aura or Equipment, when it was last attached
pub fn shadowed(g: &Game, m: PermId, source: PermId) -> bool {
    let Some(at) = now(g.perm(m)).and_then(|n| n.lost_at) else { return false };
    let s = g.perm(source);
    let attached = s.data.int(DataKey::AttachedAt);
    s.born.max(u32::try_from(attached).unwrap_or(0)) < at
}

/// is what p's permanents with tag t grant the others still given to m? One of them is newer than m's loss of
/// abilities, or m has lost none
pub fn still_given(g: &Game, p: PlayerId, m: PermId, t: Tag) -> bool {
    crate::engine::values::find(g, p, t).iter().any(|&s| !shadowed(g, m, s))
}
