//! "Does this finish that player?": one answer for every AI choice that bets on a kill (the combat tricks, Wild Ride,
//! Cave-In). It reads the damage, its kind (combat or not, infect, toxic, a commander's) and the
//! player: life, poison to 10, commander damage to 21, a life total that can't change, a player who can't lose,
//! prevented and redirected damage, double strike. It errs towards "no".

use crate::engine::combat::{can_block, double_strike, kw};
use crate::engine::values::{cmd_dmg_by, epow};
use crate::ids::{PermId, PlayerId};
use crate::state::Game;

/// one instance of damage to a player: who controls its source, the permanent that is the source (None: a spell), and
/// whether it is combat damage
#[derive(Debug, Clone, Copy)]
pub struct Blow {
    pub actor: PlayerId,
    pub source: Option<PermId>,
    pub n: i32,
    pub combat: bool,
}

impl Blow {
    /// a spell's damage
    pub fn spell(actor: PlayerId, n: i32) -> Blow {
        Blow { actor, source: None, n, combat: false }
    }
}

/// what player q has left, as damage is counted against them
#[derive(Debug, Clone)]
pub struct Toll {
    q: PlayerId,
    life: i32,
    poison: i32,
    /// combat damage added by each commander
    cmd: Vec<(PermId, i32)>,
    cmd_out: bool,
}

impl Toll {
    pub fn new(g: &Game, q: PlayerId) -> Toll {
        let pl = g.player(q);
        Toll { q, life: pl.life, poison: pl.poison as i32, cmd: vec![], cmd_out: false }
    }

    pub fn hit(&mut self, g: &Game, b: Blow) {
        if b.n <= 0 || cannot_be_finished(g, self.q) || crate::engine::life::prevents_damage(g, self.q, Some(b.actor)) {
            return;
        }
        let q = self.q;
        // a Gisela of q's halves what reaches it (a doubler is not counted: the kill must not depend on one)
        let b = Blow { n: b.n.min(crate::impls::t3_aurelia::gisela_scale(g, q, b.n)), ..b };
        let creature = b.source.filter(|&m| g.perm(m).on_bf);
        let infect = creature.is_some_and(|m| kw(g, m, "infect"));
        let poisons = crate::engine::repl::poison_ok(g, q);
        let unlife = crate::impls::tymna_cards::unlife(g, q);
        if infect || (unlife && self.life <= 0) {
            self.poison = self.poison.saturating_add(if poisons { b.n } else { 0 });
        } else if !g.player(q).life_locked {
            let floor = g.player(q).emblems.contains(&"serra") && self.life >= 1 && b.n >= self.life;
            self.life = if floor { 1 } else { self.life.saturating_sub(b.n) };
        }
        let Some(m) = creature.filter(|_| b.combat) else { return };
        if poisons {
            self.poison = self.poison.saturating_add(crate::impls::tymna_cards::toxic_of(g, m));
        }
        if g.perm(m).is_cmd {
            let k = match self.cmd.iter().position(|c| c.0 == m) {
                Some(k) => k,
                None => {
                    self.cmd.push((m, 0));
                    self.cmd.len() - 1
                }
            };
            self.cmd[k].1 = self.cmd[k].1.saturating_add(b.n);
            self.cmd_out |= cmd_dmg_by(g, q, b.actor, m).saturating_add(self.cmd[k].1) >= 21;
        }
    }

    /// would the player be out by now?
    pub fn finished(&self, g: &Game) -> bool {
        !cannot_be_finished(g, self.q)
            && ((self.life <= 0 && !crate::impls::tymna_cards::unlife(g, self.q)) || self.poison >= 10 || self.cmd_out)
    }
}

/// q can't lose now, or q's damage goes to a creature instead
fn cannot_be_finished(g: &Game, q: PlayerId) -> bool {
    crate::impls::t0_giada::cant_lose(g, q)
        || crate::impls::t6_stax::grace_active(g, q)
        || crate::impls::t12_lightpaws::pariah_of(g, q).is_some()
}

/// do these blows finish q?
pub fn finishes(g: &Game, q: PlayerId, blows: &[Blow]) -> bool {
    let mut t = Toll::new(g, q);
    for &b in blows {
        t.hit(g, b);
    }
    t.finished(g)
}

/// the blows attacker m lands unblocked, with `boost` more power: two with double strike
fn strikes(g: &Game, p: PlayerId, m: PermId, boost: i32) -> impl Iterator<Item = Blow> {
    let blow = Blow { actor: p, source: Some(m), n: (epow(g, m) + boost).max(0), combat: true };
    std::iter::repeat_n(blow, if double_strike(g, m) { 2 } else { 1 })
}

/// the blows p's `attackers` land when nothing blocks them; `boost` names one of them and the power it gains
pub fn landed(g: &Game, p: PlayerId, attackers: &[PermId], boost: Option<(PermId, i32)>) -> Vec<Blow> {
    let extra = |m: PermId| boost.filter(|b| b.0 == m).map_or(0, |b| b.1);
    attackers.iter().flat_map(|&m| strikes(g, p, m, extra(m))).collect()
}

/// one of the ways a player loses to damage
#[derive(Clone, Copy)]
enum Way {
    Life,
    Poison,
    /// this commander's combat damage
    Commander(PermId),
}

impl Way {
    /// how far the damage counted in `t` has gone this way (`start`: before it)
    fn gone(self, start: &Toll, t: &Toll) -> i32 {
        match self {
            Way::Life => start.life.saturating_sub(t.life),
            Way::Poison => t.poison.saturating_sub(start.poison),
            Way::Commander(m) => t.cmd.iter().find(|c| c.0 == m).map_or(0, |c| c.1),
        }
    }

    fn met(self, g: &Game, p: PlayerId, t: &Toll) -> bool {
        let dead = match self {
            Way::Life => t.life <= 0 && !crate::impls::tymna_cards::unlife(g, t.q),
            Way::Poison => t.poison >= 10,
            Way::Commander(m) => cmd_dmg_by(g, t.q, p, m).saturating_add(self.gone(t, t)) >= 21,
        };
        dead && !cannot_be_finished(g, t.q)
    }
}

/// do p's `attackers`, all sent at q, finish q however q blocks? (`boost` as in `landed`.) Each untapped creature of q's
/// blocks one attacker it can, and a blocked attacker deals q nothing (trample is not counted, and one blocker is taken
/// to stop a menace creature). One way of losing has to hold after the blocks that take the most off that way, with the
/// life q's lifelink blockers could gain back
pub fn finishes_through(
    g: &Game,
    p: PlayerId,
    q: PlayerId,
    attackers: &[PermId],
    boost: Option<(PermId, i32)>,
) -> bool {
    let extra = |m: PermId| boost.filter(|b| b.0 == m).map_or(0, |b| b.1);
    let ready = |&b: &PermId| g.is_creature(b) && !g.perm(b).tapped && !g.perm(b).phased;
    let blockers: Vec<PermId> = g.player(q).perms.iter().copied().filter(ready).collect();
    let linked =
        |&&b: &&PermId| (g.perm(b).lifelink || kw(g, b, "lifelink")) && attackers.iter().any(|&a| can_block(g, b, a));
    let back: i32 = blockers.iter().filter(linked).map(|&b| 2 * epow(g, b).max(0)).sum();
    let can: Vec<Vec<usize>> =
        attackers.iter().map(|&a| (0..blockers.len()).filter(|&k| can_block(g, blockers[k], a)).collect()).collect();
    let mut start = Toll::new(g, q);
    if !g.player(q).life_locked {
        start.life = start.life.saturating_add(back);
    }
    let hit = |t: &mut Toll, m: PermId| strikes(g, p, m, extra(m)).for_each(|b| t.hit(g, b));
    let commanders = attackers.iter().copied().filter(|&m| g.perm(m).is_cmd).map(Way::Commander);
    [Way::Life, Way::Poison].into_iter().chain(commanders).any(|way| {
        let weight: Vec<i32> = attackers
            .iter()
            .map(|&m| {
                let mut t = start.clone();
                hit(&mut t, m);
                way.gone(&start, &t)
            })
            .collect();
        // q stops the most: the heaviest attackers that can all be given a blocker of their own
        let mut order: Vec<usize> = (0..attackers.len()).collect();
        order.sort_by_key(|&a| std::cmp::Reverse(weight[a]));
        let mut blocking: Vec<Option<usize>> = vec![None; blockers.len()];
        let mut blocked = vec![false; attackers.len()];
        for a in order {
            blocked[a] = give_blocker(a, &can, &mut blocking, &mut vec![false; blockers.len()]);
        }
        let mut t = start.clone();
        for (a, &m) in attackers.iter().enumerate() {
            if !blocked[a] {
                hit(&mut t, m);
            }
        }
        way.met(g, p, &t)
    })
}

/// an augmenting path: a blocker for attacker a, moving those already given to others where one can stand in
fn give_blocker(a: usize, can: &[Vec<usize>], blocking: &mut [Option<usize>], tried: &mut [bool]) -> bool {
    for &k in &can[a] {
        if !std::mem::replace(&mut tried[k], true)
            && blocking[k].is_none_or(|other| give_blocker(other, can, blocking, tried))
        {
            blocking[k] = Some(a);
            return true;
        }
    }
    false
}

/// the least power one of the unblocked `open` attackers must gain for their damage to finish d, for each that could
/// (empty when the attack finishes d as it stands, or nothing would)
pub fn boost_needed(g: &Game, p: PlayerId, d: PlayerId, open: &[PermId]) -> Vec<(PermId, i32)> {
    if finishes(g, d, &landed(g, p, open, None)) {
        return vec![];
    }
    // 40: no X this cast ever pays is larger
    let need = |m: PermId| (1..=40).find(|&x| finishes(g, d, &landed(g, p, open, Some((m, x)))));
    open.iter().filter_map(|&m| need(m).map(|x| (m, x))).collect()
}
