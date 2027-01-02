//! What a triggered ability's controller chooses as it goes on the stack: its modes (CR 603.3c), its targets (CR 601.2c,
//! 603.3d) and how a divided amount is split (CR 601.2d), and the rechecks the ability makes as it resolves (CR 608.2b).
//!
//! A hand-written hook builds a `Spec` from its own legality tests and passes it, with the AI's pick, to
//! `stack::target_window`. The engine runs that call three ways: as a pure existence probe (is there a legal choice? if
//! not, the trigger is not put on the stack); as the chooser in the choose pass at push (`stack::choose_on`: a person
//! is asked, the AI's `ai` is called); and as the reader of the stored `TrigChoice` as the item resolves, with every
//! target checked again after priority. The choice lives on `hooks::Trigger::choice`, so it travels with the stack item
//! and with a copy of it (CR 707.10).
//!
//! The AI's pick takes `&Game`, so it is pure by type: the choose pass can run it at batch start on either path.

use crate::cards::Colors;
use crate::engine::values::{colors_of, may_target, protected_from, untargetable, untargetable_by_its_controller};
use crate::flow::Res;
use crate::human::{Target, choices, human_of, legal};
use crate::ids::{CardId, PermId, PlayerId};
use crate::state::Game;

/// A chosen target: a permanent, a player, a card in a graveyard (with whose graveyard), or an item on the stack
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tgt {
    Perm(PermId),
    Player(PlayerId),
    Card(CardId, PlayerId),
    Item(u32),
    /// one of its controller's counted tokens (Treasure, Food, Clue, Blood), which has no permanent of its own
    Token(&'static str),
}

impl From<Target> for Tgt {
    fn from(t: Target) -> Tgt {
        match t {
            Target::Perm(m) => Tgt::Perm(m),
            Target::Player(q) => Tgt::Player(q),
        }
    }
}

/// What a trigger's controller chose as it went on the stack: modes (CR 603.3c), targets (601.2c), division (601.2d)
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrigChoice {
    /// bit i = mode i (0 for a non-modal ability)
    pub modes: u32,
    /// (slot, target): slot = the index of the `Slot` in the `Spec`, which instance of the word "target"
    pub targets: Vec<(u8, Tgt)>,
    /// divided damage or counters, one per target in order; empty if nothing is divided
    pub split: Vec<i32>,
    /// it had at least one target as it went on the stack (CR 608.2b: with all of them gone it does nothing at all)
    pub had_targets: bool,
    /// who takes these targets for which effect, where a second one on the same target is wasted (`claim_of`)
    pub claim: Option<(PlayerId, String)>,
}

impl TrigChoice {
    /// one permanent target in slot 0 (the common case)
    pub fn of_perm(m: PermId) -> TrigChoice {
        TrigChoice { targets: vec![(0, Tgt::Perm(m))], had_targets: true, ..Default::default() }
    }
    /// one player target in slot 0
    pub fn of_player(q: PlayerId) -> TrigChoice {
        TrigChoice { targets: vec![(0, Tgt::Player(q))], had_targets: true, ..Default::default() }
    }
    /// one target in slot 0
    pub fn of(t: Tgt) -> TrigChoice {
        TrigChoice { targets: vec![(0, t)], had_targets: true, ..Default::default() }
    }
    /// no target and no mode: "up to" none
    pub fn none() -> TrigChoice {
        TrigChoice::default()
    }
    /// modes only
    pub fn with_modes(modes: u32) -> TrigChoice {
        TrigChoice { modes, ..Default::default() }
    }
    /// add a target to a slot
    pub fn and(mut self, slot: u8, t: Tgt) -> TrigChoice {
        self.targets.push((slot, t));
        self.had_targets = true;
        self
    }
    /// every permanent it targets
    pub fn all_perms(&self) -> Vec<PermId> {
        self.targets.iter().filter_map(|&(_, t)| if let Tgt::Perm(m) = t { Some(m) } else { None }).collect()
    }
    pub fn mode(&self, i: u8) -> bool {
        self.modes >> i & 1 == 1
    }
    /// the targets of one slot, in the order chosen
    pub fn slot(&self, slot: u8) -> impl Iterator<Item = Tgt> + '_ {
        self.targets.iter().filter(move |(s, _)| *s == slot).map(|&(_, t)| t)
    }
    pub fn perm(&self, slot: u8) -> Option<PermId> {
        self.perms(slot).first().copied()
    }
    pub fn perms(&self, slot: u8) -> Vec<PermId> {
        self.slot(slot).filter_map(|t| if let Tgt::Perm(m) = t { Some(m) } else { None }).collect()
    }
    pub fn player(&self, slot: u8) -> Option<PlayerId> {
        self.slot(slot).find_map(|t| if let Tgt::Player(q) = t { Some(q) } else { None })
    }
    pub fn card(&self, slot: u8) -> Option<CardId> {
        self.slot(slot).find_map(|t| if let Tgt::Card(c, _) = t { Some(c) } else { None })
    }
    pub fn cards(&self, slot: u8) -> Vec<CardId> {
        self.slot(slot).filter_map(|t| if let Tgt::Card(c, _) = t { Some(c) } else { None }).collect()
    }
    /// the first permanent target of any slot: what `StackItem::ctx.target` shows a responder
    pub fn first_perm(&self) -> Option<PermId> {
        self.targets.iter().find_map(|&(_, t)| if let Tgt::Perm(m) = t { Some(m) } else { None })
    }
    /// the first player target of any slot: `StackItem::ctx.face`
    pub fn first_player(&self) -> Option<PlayerId> {
        self.targets.iter().find_map(|&(_, t)| if let Tgt::Player(q) = t { Some(q) } else { None })
    }
    /// A target a responder changed while the item waited (`StackItem::ctx.target` and `ctx.face` are the choice's first
    /// permanent and first player, as the item went on the stack) is the choice now (CR 608.2b). A changed permanent
    /// replaces the first permanent target, a changed player the first player target; where the choice named only the
    /// other kind, the target changes kind.
    pub fn sync_mirror(&mut self, perm: Option<PermId>, face: Option<PlayerId>) {
        let (was_perm, was_face) = (self.first_perm(), self.first_player());
        let first = |ts: &mut Vec<(u8, Tgt)>, perm: bool| -> Option<usize> {
            ts.iter().position(|(_, t)| matches!(t, Tgt::Perm(_)) == perm && matches!(t, Tgt::Perm(_) | Tgt::Player(_)))
        };
        if perm != was_perm
            && let Some(m) = perm
        {
            if let Some(i) = first(&mut self.targets, true) {
                self.targets[i].1 = Tgt::Perm(m);
            } else if face != was_face
                && face.is_none()
                && let Some(i) = first(&mut self.targets, false)
            {
                self.targets[i].1 = Tgt::Perm(m); // the player it named became a permanent
            }
        }
        if face != was_face
            && let Some(q) = face
        {
            if let Some(i) = first(&mut self.targets, false) {
                self.targets[i].1 = Tgt::Player(q);
            } else if perm.is_none()
                && let Some(i) = first(&mut self.targets, true)
            {
                self.targets[i].1 = Tgt::Player(q); // the permanent it named became a player
            }
        }
    }
    /// the target at the end of a name: " -> Sol Ring (P2)"
    pub fn describe(&self, g: &Game, viewer: PlayerId) -> String {
        let v: Vec<String> = self.targets.iter().map(|&(_, t)| describe(g, viewer, t)).collect();
        v.join(", ")
    }
}

/// the name of a target, as a person's prompt and the stack view show it
pub fn describe(g: &Game, viewer: PlayerId, t: Tgt) -> String {
    match t {
        Tgt::Perm(m) => legal::describe_target(g, viewer, Target::Perm(m)),
        Tgt::Player(q) => legal::describe_target(g, viewer, Target::Player(q)),
        Tgt::Card(c, q) if q == viewer => choices::card_label(g, c),
        Tgt::Card(c, q) => format!("{} ({}'s graveyard)", choices::card_label(g, c), g.player(q).name),
        Tgt::Token(kind) => format!("a {kind} token"),
        Tgt::Item(id) => g.stack.iter().find(|it| it.id == id).map_or_else(|| "a spell".into(), |it| it.name.clone()),
    }
}

/// the choices already made in the choose pass being run (the AI that spreads its targets reads them: Snapcaster's
/// duplicate rule, Terror of the Peaks' overkill), then the choices of the triggers already on the stack
pub fn pending_choices(g: &Game) -> Vec<&TrigChoice> {
    let mut v: Vec<&TrigChoice> = g.trig_pending.iter().collect();
    v.extend(g.stack.iter().filter_map(|it| it.ctx.trigger.as_deref().and_then(|t| t.choice.as_deref())));
    v
}

// ------------------------------------------------------------------ two waiting effects, one target
/// the key all removal shares: exile, destroy, bounce, tuck, gain control
pub const REMOVAL: &str = "removal";

/// The effect a trigger's window name stands for, where a second one on the same permanent is wasted: all removal is
/// one effect, anything else its own name. None: damage, counters and pump add up on one target
pub fn claim_of(name: &str) -> Option<String> {
    let n = name.to_ascii_lowercase();
    let removes = n.split(|c: char| !c.is_ascii_alphabetic()).any(|w| matches!(w, "exile" | "destroy" | "bounce"))
        && !["return it", "blink", "flicker"].iter().any(|w| n.contains(w));
    if removes || n.contains("gain control") || n.contains("owner's hand") {
        return Some(REMOVAL.to_string());
    }
    const ADDS: [&str; 8] = ["damage", "deals", "counter", "gets", "+", "life", "fight", "copy"];
    (!ADDS.iter().any(|w| n.contains(w))).then_some(n)
}

/// the permanents p's waiting, uncountered items already take for effect `key`
pub fn claimed(g: &Game, p: PlayerId, key: &str) -> Vec<PermId> {
    let mine = |c: &&TrigChoice| c.claim.as_ref().is_some_and(|(q, k)| *q == p && k == key);
    let mut out: Vec<PermId> = g.trig_pending.iter().filter(mine).flat_map(TrigChoice::all_perms).collect();
    for it in g.stack.iter().filter(|it| it.controller == p && !it.countered) {
        if let Some((cd, idx)) = it.ctx.dsl_ab {
            out.extend(it.ctx.target.filter(|&t| crate::dsl::takes(g, it, cd, idx, t, key)));
        } else if let Some(c) = it.ctx.trigger.as_deref().and_then(|t| t.choice.as_deref()).filter(mine) {
            out.extend(c.all_perms());
        }
    }
    out
}

/// The AI's pick, kept off what its waiting items already take: `pick` as it is, unless it names a claimed permanent
/// and the same pick without those finds another (for removal of an opponent's permanent, an opponent's again). The
/// claimed permanents are still on the battlefield, so an opponent's permanent that p may not target now is left out
/// too: a claimed Shalai still gives the others hexproof
pub fn spread<T>(
    g: &Game,
    p: PlayerId,
    key: &str,
    pick: &dyn Fn(&Game) -> Option<T>,
    perms: fn(&T) -> Vec<PermId>,
) -> Option<T> {
    let first = pick(g)?;
    let named = perms(&first);
    let taken = claimed(g, p, key);
    if !named.iter().any(|m| taken.contains(m)) {
        return Some(first);
    }
    let mut without = g.clone();
    let barred = all_perms(g).into_iter().filter(|&m| g.perm(m).owner != p && !may_target(g, p, g.targeting, m));
    for m in taken.iter().copied().chain(barred) {
        let o = without.perm(m).owner;
        let pl = without.player_mut(o);
        pl.perms.retain(|&x| x != m);
        pl.lands.retain(|&x| x != m);
        without.perm_mut(m).on_bf = false;
    }
    let theirs = |ms: &[PermId]| ms.iter().all(|&m| g.perm(m).owner != p);
    let other = pick(&without).filter(|o| {
        let ms = perms(o);
        !ms.is_empty() && !ms.iter().any(|m| taken.contains(m)) && (key != REMOVAL || !theirs(&named) || theirs(&ms))
    });
    Some(other.unwrap_or(first))
}

// ------------------------------------------------------------------ legality
/// is permanent `m` a legal target of the ability of `src` that `ctl` controls (CR 113.8: not whoever controls `src`
/// now), by `filter`: on the battlefield, not phased out, not hexproof or shroud against an opponent, and no protection
/// from a colour of the source. (`ctl`'s own permanent: hexproof lets them target it.)
pub fn perm_legal(
    g: &Game,
    ctl: PlayerId,
    src: Option<PermId>,
    m: PermId,
    filter: &dyn Fn(&Game, PermId) -> bool,
) -> bool {
    let x = g.perm(m);
    if !x.on_bf || x.phased || !filter(g, m) {
        return false;
    }
    let colours = src.map_or(Colors::NONE, |s| colors_of(g, s));
    if x.owner == ctl {
        return !untargetable_by_its_controller(g, m, colours);
    }
    !(untargetable(g, m) || protected_from(g, m, colours))
}

/// is player `q` a legal target of `ctl`'s ability, by `filter`: still in the game, not unable to be targeted (Leyline
/// of Sanctity and Shalai keep an opponent from targeting them)
pub fn player_legal(g: &Game, ctl: PlayerId, q: PlayerId, filter: &dyn Fn(&Game, PlayerId) -> bool) -> bool {
    crate::engine::values::may_target_player(g, ctl, q, g.targeting) && filter(g, q)
}

/// is graveyard card `c` still in `owner`'s graveyard (CR 400.7: a card that left it is a new object; the engine has no
/// zone-change identity for cards, so one that left and came back counts as the same: named limit L1)
pub fn card_legal(g: &Game, owner: PlayerId, c: CardId) -> bool {
    g.player(owner).gy.contains(&c)
}

/// the opponents `p`'s spell or ability may target: where the AI picks the player of a drain, a ping or any other
/// "target opponent" or "target player"
pub fn target_opps(g: &Game, p: PlayerId) -> Vec<PlayerId> {
    let mut out: Vec<PlayerId> = g.opps(p).filter(|&q| player_legal(g, p, q, &|_, _| true)).collect();
    // one whose life can't change may be targeted, and the AI picks it only where there is no other
    if out.iter().any(|&q| !g.player(q).life_locked) {
        out.retain(|&q| !g.player(q).life_locked);
    }
    out
}

// ------------------------------------------------------------------ the spec
/// One instance of the word "target" in the ability's text (or one `up to N` group)
pub struct Slot<'a> {
    /// the person's prompt: "Reaper King: destroy which permanent?"
    pub label: &'a str,
    /// (1,1) target; (0,1) up to one; (0,2) up to two; (0,MAX) any number; (1,3) one to three
    pub min: u8,
    pub max: u8,
    /// the mode this slot belongs to (None: every mode)
    pub mode: Option<u8>,
    /// every legal target now: filter and targetability, never the AI's taste
    pub cands: &'a dyn Fn(&Game) -> Vec<Tgt>,
    /// the same test for one target: the recheck as it resolves
    pub legal: &'a dyn Fn(&Game, Tgt) -> bool,
    /// a trigger that a batch of tokens makes many of (Terror of the Peaks): a person is asked once whether every one of
    /// them goes to the same target (`human::choices::DamageBatch`)
    pub batched: bool,
    /// a person is asked even when only one target is legal (the card's question has always been put to them)
    pub asked: bool,
}

impl<'a> Slot<'a> {
    /// exactly one target
    pub fn one(
        label: &'a str,
        cands: &'a dyn Fn(&Game) -> Vec<Tgt>,
        legal: &'a dyn Fn(&Game, Tgt) -> bool,
    ) -> Slot<'a> {
        Slot { label, min: 1, max: 1, mode: None, cands, legal, batched: false, asked: false }
    }
    /// up to `n` targets (zero is a legal choice)
    pub fn up_to(
        n: u8,
        label: &'a str,
        cands: &'a dyn Fn(&Game) -> Vec<Tgt>,
        legal: &'a dyn Fn(&Game, Tgt) -> bool,
    ) -> Slot<'a> {
        Slot { label, min: 0, max: n, mode: None, cands, legal, batched: false, asked: false }
    }
    /// ask a person once per batch whether every trigger of it takes the same target
    pub fn batched(mut self) -> Slot<'a> {
        self.batched = true;
        self
    }
    /// ask a person even when only one target is legal
    pub fn always_asked(mut self) -> Slot<'a> {
        self.asked = true;
        self
    }
    /// this slot belongs to mode `i`
    pub fn in_mode(mut self, i: u8) -> Slot<'a> {
        self.mode = Some(i);
        self
    }
    fn applies(&self, modes: u32, modal: bool) -> bool {
        !modal || self.mode.is_none_or(|i| modes >> i & 1 == 1)
    }
}

/// the modes of a modal ability: "choose one" (1,1), "choose any number" (0,n), "choose one or more" (1,n)
pub struct Modes<'a> {
    pub labels: &'a [&'a str],
    pub min: u8,
    pub max: u8,
    /// not empty: a person is asked each mode in turn as a yes or no question, "<this>: <label>?" (Rankle's practice
    /// prompts), instead of picking from a list
    pub each: &'a str,
}

pub struct Spec<'a> {
    pub modes: Option<Modes<'a>>,
    pub slots: &'a [Slot<'a>],
    /// damage or counters divided among the targets (CR 601.2d): the total
    pub divide: Option<i32>,
}

/// the AI's pick: pure by type (`&Game`). None = the legacy "the AI skips it" (honoured only while `!g.ttgt_full`)
pub type AiPick<'a> = &'a dyn Fn(&Game) -> Option<TrigChoice>;

impl<'a> Spec<'a> {
    /// one targeted slot, no modes
    pub fn single(slot: &'a Slot<'a>) -> Spec<'a> {
        Spec { modes: None, slots: std::slice::from_ref(slot), divide: None }
    }
    /// several slots, no modes
    pub fn slots(slots: &'a [Slot<'a>]) -> Spec<'a> {
        Spec { modes: None, slots, divide: None }
    }
    /// a modal ability (its slots name their modes)
    pub fn modal(modes: Modes<'a>, slots: &'a [Slot<'a>]) -> Spec<'a> {
        Spec { modes: Some(modes), slots, divide: None }
    }

    fn modal_flag(&self) -> bool {
        self.modes.is_some()
    }

    /// can mode `i` be chosen: each of its slots that needs a target has one (CR 603.3c)
    fn mode_choosable(&self, g: &Game, i: u8) -> bool {
        self.slots.iter().filter(|s| s.mode == Some(i) && s.min >= 1).all(|s| (s.cands)(g).len() >= s.min as usize)
    }

    /// the modes that can be chosen now, as bits
    pub fn choosable_modes(&self, g: &Game) -> u32 {
        let Some(m) = &self.modes else { return 0 };
        (0..m.labels.len() as u8).filter(|&i| self.mode_choosable(g, i)).fold(0, |a, i| a | 1 << i)
    }

    /// CR 603.3d: is there a legal choice? A slot with `min >= 1` has at least `min` candidates; a modal ability can
    /// choose some mode (or none is required: "choose any number" can always choose zero, and the choose pass removes the
    /// trigger then). Pure.
    pub fn exists(&self, g: &Game) -> bool {
        match &self.modes {
            None => self.slots.iter().all(|s| s.min == 0 || (s.cands)(g).len() >= s.min as usize),
            Some(m) => {
                if m.min == 0 {
                    return true;
                }
                // at least `min` modes can be chosen
                self.choosable_modes(g).count_ones() >= m.min as u32
            }
        }
    }

    /// does the choice satisfy the counts, the modes and every target's legality?
    pub fn validate(&self, g: &Game, ch: &TrigChoice) -> Result<(), String> {
        let modal = self.modal_flag();
        if let Some(m) = &self.modes {
            let n = ch.modes.count_ones() as u8;
            if n < m.min || n > m.max {
                return Err(format!("{n} modes chosen, {}..={} allowed", m.min, m.max));
            }
            if ch.modes >> m.labels.len() != 0 {
                return Err("a mode bit past the last mode".into());
            }
            for i in 0..m.labels.len() as u8 {
                if ch.mode(i) && !self.mode_choosable(g, i) {
                    return Err(format!("mode {i} has no legal target"));
                }
            }
        }
        for (k, s) in self.slots.iter().enumerate() {
            let ts: Vec<Tgt> = ch.slot(k as u8).collect();
            if !s.applies(ch.modes, modal) {
                if !ts.is_empty() {
                    return Err(format!("slot {k} has targets but its mode is not chosen"));
                }
                continue;
            }
            if ts.len() < s.min as usize || ts.len() > s.max as usize {
                return Err(format!("slot {k}: {} targets, {}..={} allowed", ts.len(), s.min, s.max));
            }
            for (i, t) in ts.iter().enumerate() {
                if ts[..i].contains(t) {
                    return Err(format!("slot {k}: a target twice"));
                }
                if !(s.legal)(g, *t) {
                    return Err(format!("slot {k}: {t:?} is not legal"));
                }
            }
        }
        if let Some(n) = self.divide
            && !ch.split.is_empty()
            && ch.split.iter().sum::<i32>() != n
        {
            return Err("the division does not add up".into());
        }
        Ok(())
    }

    /// drop the targets that are not legal now (release builds: a chooser that picked an illegal one is filtered)
    pub fn sanitize(&self, g: &Game, ch: &mut TrigChoice) {
        let slots = self.slots;
        ch.targets.retain(|&(k, t)| slots.get(k as usize).is_some_and(|s| (s.legal)(g, t)));
    }

    /// The recheck as the ability resolves (CR 608.2b): drop each target that is no longer legal. False when it had
    /// targets and none is left: the whole ability does nothing.
    pub fn recheck(&self, g: &Game, ch: &mut TrigChoice) -> bool {
        let before = ch.targets.len();
        let slots = self.slots;
        let mut dropped: Vec<usize> = vec![];
        let mut i = 0;
        ch.targets.retain(|&(k, t)| {
            let ok = slots.get(k as usize).is_some_and(|s| (s.legal)(g, t));
            if !ok {
                dropped.push(i);
            }
            i += 1;
            ok
        });
        if !ch.split.is_empty() && ch.split.len() == before {
            for &d in dropped.iter().rev() {
                ch.split.remove(d); // damage assigned to an illegal target is not dealt
            }
        }
        !(ch.had_targets && ch.targets.is_empty())
    }

    /// `ai(g)`'s pick, or, with `ttgt_full`, a legal choice when it skipped (CR 603.3d removes a trigger only when no
    /// legal choice exists): the first legal candidates, an opponent's before the controller's own. (The flip PR gives the
    /// AI a least-bad ordering.)
    pub fn force_legal(&self, g: &Game, p: PlayerId) -> Option<TrigChoice> {
        let mut ch = TrigChoice::default();
        if let Some(m) = &self.modes {
            let ok = self.choosable_modes(g);
            let mut bits = 0u32;
            for i in 0..m.labels.len() as u8 {
                if ok >> i & 1 == 1 && (bits.count_ones() as u8) < m.min.max(1) {
                    bits |= 1 << i;
                }
            }
            if bits == 0 {
                return None;
            }
            ch.modes = bits;
        }
        let modal = self.modal_flag();
        for (k, s) in self.slots.iter().enumerate() {
            if !s.applies(ch.modes, modal) || s.min == 0 {
                continue;
            }
            let mut cs = (s.cands)(g);
            let foreign = |t: &Tgt| match *t {
                Tgt::Perm(m) => g.perm(m).owner != p,
                Tgt::Player(q) => q != p,
                Tgt::Card(_, o) => o != p,
                Tgt::Item(_) => true,
                Tgt::Token(_) => false,
            };
            cs.sort_by_key(|t| !foreign(t)); // stable: opponents' first
            if cs.len() < s.min as usize {
                return None;
            }
            for t in cs.into_iter().take(s.min as usize) {
                ch.targets.push((k as u8, t));
            }
        }
        ch.had_targets = !ch.targets.is_empty();
        Some(ch)
    }

    /// The controller's choice: a person is asked, mode by mode and slot by slot; the AI's `ai` is called. `None`: the
    /// trigger is removed (no legal choice, no mode chosen, or the AI's legacy skip while `!ttgt_full`).
    ///
    /// An AI pick that is not legal is recorded (`ProbeAudit::chooser_illegal`, under `who`: the source and the
    /// ability) and filtered; if that leaves a required slot empty, a legal choice is made instead (the AI's pick must
    /// not cost the trigger when a legal one exists, CR 603.3d).
    pub fn choose(&self, g: &mut Game, p: PlayerId, ai: AiPick, who: &str) -> Res<Option<TrigChoice>> {
        if !self.exists(g) {
            return Ok(None);
        }
        let mut ch = if human_of(g, p).is_some() {
            match self.ask(g, p)? {
                Some(c) => c,
                None => return Ok(None),
            }
        } else {
            match ai(&*g) {
                Some(c) => c,
                None if g.ttgt_full => match self.force_legal(g, p) {
                    Some(c) => c,
                    None => return Ok(None),
                },
                None => return Ok(None),
            }
        };
        if self.modal_flag() && ch.modes == 0 {
            return Ok(None); // CR 603.3c: no mode chosen, the trigger is removed
        }
        if let Err(why) = self.validate(g, &ch) {
            if let Some(a) = g.probe_audit.as_mut() {
                a.chooser_illegal.insert(format!("{who}: {why}"));
            }
            // a chooser that picked an illegal target: a required slot left empty is filled, else it is dropped
            self.sanitize(g, &mut ch);
            if self.validate(g, &ch).is_err() {
                match self.force_legal(g, p) {
                    Some(c) => ch = c,
                    None => return Ok(None),
                }
            }
        }
        ch.had_targets = !ch.targets.is_empty();
        Ok(Some(ch))
    }

    /// a person's choice: the modes, then each slot of the chosen modes
    fn ask(&self, g: &mut Game, p: PlayerId) -> Res<Option<TrigChoice>> {
        let mut ch = TrigChoice::default();
        if let Some(m) = &self.modes
            && !m.each.is_empty()
        {
            for i in (0..m.labels.len() as u8).filter(|&i| self.mode_choosable(g, i)) {
                if choices::yes_no(g, p, &format!("{}: {}?", m.each, m.labels[i as usize]))? {
                    ch.modes |= 1 << i;
                }
            }
            if ch.modes == 0 {
                return Ok(None);
            }
        } else if let Some(m) = &self.modes {
            let mut left: Vec<u8> = (0..m.labels.len() as u8).filter(|&i| self.mode_choosable(g, i)).collect();
            let cap = (m.max as usize).min(left.len());
            for n in 0..cap {
                if left.is_empty() {
                    break;
                }
                let labels: Vec<String> = left.iter().map(|&i| m.labels[i as usize].to_string()).collect();
                let optional = n >= m.min as usize;
                if !optional && left.len() == 1 {
                    ch.modes |= 1 << left.remove(0); // the only mode that can be chosen: no question
                    continue;
                }
                let prompt = if m.max > 1 {
                    format!("choose a mode ({} of up to {})", n + 1, m.max)
                } else {
                    "choose a mode".to_string()
                };
                let pick = if optional {
                    choices::choose(g, p, "mode", &prompt, &labels, Some("done"), None)?
                } else {
                    Some(choices::choose_one(g, p, "mode", &prompt, &labels)?)
                };
                let Some(k) = pick else { break };
                ch.modes |= 1 << left.remove(k);
            }
            if ch.modes == 0 {
                return Ok(None);
            }
        }
        let modal = self.modal_flag();
        for (k, s) in self.slots.iter().enumerate() {
            if !s.applies(ch.modes, modal) {
                continue;
            }
            let mut left = (s.cands)(g);
            let cap = (s.max as usize).min(left.len());
            for n in 0..cap {
                if left.is_empty() {
                    break;
                }
                if s.min == 1 && s.max == 1 && left.len() == 1 && !s.asked {
                    ch.targets.push((k as u8, left[0])); // the only target there is: no question (as for a single mode)
                    break;
                }
                let labels: Vec<String> = left.iter().map(|&t| describe(g, p, t)).collect();
                if s.batched && s.max == 1 && s.min == 1 {
                    let t = ask_batched(g, p, s.label, &left, &labels)?;
                    ch.targets.push((k as u8, t));
                    break;
                }
                let prompt =
                    if s.max > 1 { format!("{} ({} of up to {})", s.label, n + 1, s.max) } else { s.label.into() };
                let pick = if n >= s.min as usize {
                    let out = if s.max == 1 { "none (no target)" } else { "no (more) targets" };
                    choices::choose(g, p, "target", &prompt, &labels, Some(out), None)?
                } else {
                    Some(choices::choose_one(g, p, "target", &prompt, &labels)?)
                };
                let Some(i) = pick else { break };
                ch.targets.push((k as u8, left.remove(i)));
            }
        }
        ch.had_targets = !ch.targets.is_empty();
        Ok(Some(ch))
    }
}

/// A batch of triggers (Terror of the Peaks with several tokens) asks a person once whether every one goes to the same
/// target (`human::choices::DamageBatch`); later ones take it while it is still legal, else the person is asked again.
fn ask_batched(g: &mut Game, p: PlayerId, label: &str, left: &[Tgt], labels: &[String]) -> Res<Tgt> {
    let Some(mut b) = g.damage_batch.clone() else {
        return Ok(left[choices::choose_one(g, p, "target", label, labels)?]);
    };
    if let Some(Target::Perm(m)) = b.same
        && left.contains(&Tgt::Perm(m))
    {
        return Ok(Tgt::Perm(m));
    }
    if let Some(Target::Player(q)) = b.same
        && left.contains(&Tgt::Player(q))
    {
        return Ok(Tgt::Player(q));
    }
    if b.same.is_some() {
        b = choices::DamageBatch::default(); // the target is gone: ask again for the rest
    }
    if !b.asked {
        b.asked = true;
        let src = label.split(':').next().unwrap_or(label);
        let prompt =
            format!("{src}: this triggers once for each creature that enters. Aim all of them at the same target?");
        let opts = vec!["yes, the same target for all of them".to_string(), "no, I'll choose each target".to_string()];
        if choices::choose_one(g, p, "choose", &prompt, &opts)? == 0 {
            let k = choices::choose_one(g, p, "target", &format!("{src}: which target for all of them?"), labels)?;
            b.same = match left[k] {
                Tgt::Perm(m) => Some(Target::Perm(m)),
                Tgt::Player(q) => Some(Target::Player(q)),
                _ => None,
            };
            g.damage_batch = Some(b);
            return Ok(left[k]);
        }
    }
    g.damage_batch = Some(b);
    Ok(left[choices::choose_one(g, p, "target", label, labels)?])
}

/// every legal permanent for a slot: `universe` filtered by `perm_legal`
pub fn legal_perms(
    g: &Game,
    ctl: PlayerId,
    src: Option<PermId>,
    universe: impl Iterator<Item = PermId>,
    filter: &dyn Fn(&Game, PermId) -> bool,
) -> Vec<Tgt> {
    universe.filter(|&m| perm_legal(g, ctl, src, m, filter)).map(Tgt::Perm).collect()
}

/// every permanent on the battlefield, as the universe of a slot
pub fn all_perms(g: &Game) -> Vec<PermId> {
    g.players.iter().filter(|q| q.alive).flat_map(|q| q.perms.iter().chain(q.lands.iter()).copied()).collect()
}

/// every permanent of `filter` that `ctl`'s ability of `src` may target
pub fn perms_where(g: &Game, ctl: PlayerId, src: Option<PermId>, filter: &dyn Fn(&Game, PermId) -> bool) -> Vec<Tgt> {
    legal_perms(g, ctl, src, all_perms(g).into_iter(), filter)
}

/// every player `ctl`'s ability may target, by `filter`
pub fn players_where(g: &Game, ctl: PlayerId, filter: &dyn Fn(&Game, PlayerId) -> bool) -> Vec<Tgt> {
    g.players.iter().filter(|q| player_legal(g, ctl, q.id, filter)).map(|q| Tgt::Player(q.id)).collect()
}

/// every creature, planeswalker and player that `ctl`'s damage from `src` may hit ("any target")
pub fn any_target(g: &Game, ctl: PlayerId, src: Option<PermId>) -> Vec<Tgt> {
    choices::targets_by(g, ctl, choices::by(g, src))
        .into_iter()
        .filter(|t| match *t {
            Target::Player(q) => player_legal(g, ctl, q, &|_, _| true),
            Target::Perm(_) => true,
        })
        .map(Tgt::from)
        .collect()
}

/// is `t` still a legal "any target" of `ctl`'s damage from `src`
pub fn any_target_legal(g: &Game, ctl: PlayerId, src: Option<PermId>, t: Tgt) -> bool {
    match t {
        Tgt::Perm(m) => any_target(g, ctl, src).contains(&Tgt::Perm(m)),
        Tgt::Player(q) => any_target(g, ctl, src).contains(&Tgt::Player(q)),
        _ => false,
    }
}
